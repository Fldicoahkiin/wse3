//! Meshes, materials and textures of the game on their way to the renderer.
//!
//! A [`Catalog`] collects what a scene needs, each thing once, without opening files. [`load`] then
//! reads and decodes on worker threads, and hands everything to the renderer on the calling thread,
//! a few megabytes at a time.

use crate::{
    account::{Claim, Held},
    garment::Garment,
    looks::{Kept, Small},
    remade::{self, FromPacks, Remade},
    techniques,
};
use anyhow::{Context, Result};
use glam::Vec3;
use openwarband_assets::{Error, Geometry, Library, Located, Part, Shape};
use openwarband_remaster::{
    Packs,
    picture::{self, About, Reads},
    shape::Shape as Model,
};
use openwarband_render::{
    Alpha, Cover, CoverSurface, Draw, Image, Indices, Material, MaterialId, MeshData, MeshId,
    PixelFormat, Renderer, Technique, TechniqueId, TextureId, TextureSource, TextureUse, Vertex,
};
use openwarband_table::Words;
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

/// Flag of materials whose surfaces are as bright on every side. Leaves and grass have it.
pub(crate) const EVEN_LIGHT: u32 = 0x40;
/// Flag of materials for coarse levels of detail.
const COARSE: u32 = 0x8_0000;

#[derive(Clone, Debug, Default)]
pub struct MeshContent {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// A sphere around a mesh.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sphere {
    pub center: Vec3,
    pub radius: f32,
}

/// A vertex without a skeleton or a place for a normal map.
pub fn vertex(position: Vec3, normal: Vec3, uv: [f32; 2]) -> Vertex {
    Vertex {
        position: position.into(),
        normal: normal.into(),
        tangent: [0.0; 4],
        uv,
        color: [255; 4],
        joints: [0; 4],
        weights: [0.0; 4],
    }
}

impl MeshContent {
    /// A mesh of the game, in a frame of its vertex animation or in its first.
    pub(crate) fn of_game(mesh: Located, frame: Option<i32>) -> Result<Self> {
        let geometry = mesh.archive.geometry(mesh.mesh, frame)?;
        Ok(Self { vertices: vertices(&geometry), indices: geometry.indices })
    }

    pub(crate) fn sphere(&self) -> Sphere {
        let points = || self.vertices.iter().map(|v| Vec3::from(v.position));
        let start = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        let (low, high) = points().fold(start, |(low, high), p| (low.min(p), high.max(p)));
        let center = (low + high) * 0.5;
        Sphere { center, radius: points().map(|p| p.distance(center)).fold(0.0, f32::max) }
    }

    /// Turns the front of every triangle to the other side.
    fn turn(&mut self) {
        self.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
        self.vertices.iter_mut().for_each(|vertex| vertex.tangent[3] *= -1.0);
    }

    /// Lets a texture repeat once in so many metres, on average over the whole mesh.
    fn repeat_every(&mut self, metres: f32) {
        let (mut seen, mut painted) = (0.0, 0.0);
        for corners in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = corners.map(|corner| &self.vertices[corner as usize]);
            let edges = [b, c].map(|v| Vec3::from(v.position) - Vec3::from(a.position));
            seen += edges[0].cross(edges[1]).length();
            let [s, t] = [b, c].map(|v| [v.uv[0] - a.uv[0], v.uv[1] - a.uv[1]]);
            painted += (s[0] * t[1] - s[1] * t[0]).abs();
        }
        let share = (seen / painted).sqrt() / metres;
        if share.is_normal() {
            self.vertices.iter_mut().for_each(|vertex| vertex.uv = vertex.uv.map(|c| c * share));
        }
    }

    /// Works out which way the texture runs, unless the file says it.
    ///
    /// Lengyel, "Foundations of Game Engine Development, Volume 2: Rendering", 2019, section 7.5.
    fn make_tangents(&mut self) {
        if self.vertices.iter().any(|vertex| vertex.tangent != [0.0; 4]) {
            return;
        }
        let mut sums = vec![[Vec3::ZERO; 2]; self.vertices.len()];
        for corners in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = corners.map(|corner| &self.vertices[corner as usize]);
            let edges = [b, c].map(|v| Vec3::from(v.position) - Vec3::from(a.position));
            let [s, t] = [b, c].map(|v| [v.uv[0] - a.uv[0], v.uv[1] - a.uv[1]]);
            let area = s[0] * t[1] - s[1] * t[0];
            if area == 0.0 {
                continue;
            }
            let along = (edges[0] * t[1] - edges[1] * s[1]) / area;
            let down = (edges[1] * s[0] - edges[0] * t[0]) / area;
            for corner in corners {
                let [x, y] = &mut sums[*corner as usize];
                (*x, *y) = (*x + along, *y + down);
            }
        }
        for (vertex, [along, down]) in self.vertices.iter_mut().zip(sums) {
            let normal = Vec3::from(vertex.normal);
            let tangent = (along - normal * normal.dot(along)).normalize_or_zero();
            let side = if normal.cross(tangent).dot(down) < 0.0 { -1.0 } else { 1.0 };
            vertex.tangent = tangent.extend(side).to_array();
        }
    }
}

/// What a material of a pack changes about a mesh of the game.
#[derive(Clone, Copy, Debug)]
pub struct Fresh {
    /// How much one repeat of its pictures covers, if it says that.
    pub metres: Option<f32>,
}

/// A part of a level of a model that a pack has.
#[derive(Clone)]
pub struct Remake {
    pub(crate) model: Arc<Model>,
    pub(crate) at: usize,
    pub(crate) part: usize,
    pub(crate) turned: bool,
    /// What somebody wears bends as the original does.
    pub(crate) garment: Option<Arc<Garment>>,
}

impl Remake {
    pub(crate) fn content(self) -> MeshContent {
        let part = &self.model.levels[self.at].1[self.part];
        let (vertices, indices) = (part.vertices.clone(), part.indices.clone());
        let mut content = MeshContent { vertices, indices };
        self.garment.into_iter().for_each(|garment| garment.fit(&mut content));
        if self.turned {
            content.turn();
        }
        content
    }
}

/// Where a mesh comes from.
#[derive(Clone)]
pub enum MeshSource<'a> {
    Game {
        mesh: Located<'a>,
        frame: Option<i32>,
        shape: Option<Shape>,
        mirror: bool,
        /// Lit from above on every side, as the game does with leaves.
        even: bool,
        /// For places that mirror, which turn the front of a triangle to its back.
        turned: bool,
        /// Its material is one of a pack.
        fresh: Option<Fresh>,
    },
    Remade(Remake),
    Made(MeshContent),
}

pub struct MeshEntry<'a> {
    pub name: String,
    pub source: MeshSource<'a>,
}

fn vertices(geometry: &Geometry) -> Vec<Vertex> {
    let vertex = |v: &openwarband_assets::Vertex| Vertex {
        position: v.position,
        normal: v.normal,
        tangent: v.tangent,
        uv: v.uv,
        color: v.color,
        joints: v.skin.bones,
        weights: v.skin.weights,
    };
    geometry.vertices.iter().map(vertex).collect()
}

impl MeshSource<'_> {
    pub fn content(self) -> Result<MeshContent> {
        match self {
            Self::Made(content) => Ok(content),
            Self::Remade(remake) => Ok(remake.content()),
            Self::Game { mesh, frame, shape, mirror, even, turned, fresh } => {
                let shape = shape.as_deref().unwrap_or_default();
                let mut geometry = mesh.archive.shaped(mesh.mesh, frame, shape)?;
                if mirror {
                    geometry.mirror();
                }
                let mut vertices = vertices(&geometry);
                if even {
                    for vertex in &mut vertices {
                        (vertex.normal, vertex.tangent) = ([0.0, 0.0, 1.0], [0.0; 4]);
                    }
                }
                let mut content = MeshContent { vertices, indices: geometry.indices };
                if let Some(Fresh { metres }) = fresh {
                    // The new one has a normal map, and the original one may have had none.
                    content.make_tangents();
                    metres.into_iter().for_each(|metres| content.repeat_every(metres));
                }
                if turned {
                    content.turn();
                }
                Ok(content)
            }
        }
    }
}

type MeshKey = (*const openwarband_assets::Mesh, Option<i32>, bool, bool, Vec<u32>);

#[derive(Clone)]
pub enum TextureEntry {
    File(PathBuf),
    /// RGBA, 8 bits each
    Pixels {
        size: [u32; 2],
        pixels: Vec<u8>,
    },
    /// Of a pack, and ready.
    Remade {
        held: Arc<Held>,
        reads: Reads,
    },
    /// Of a pack, in place of a file of the game.
    Instead {
        path: PathBuf,
        reads: Reads,
        original: PathBuf,
        /// What its file says, its longest side at most, and the room for that. Nothing for a file that cannot be used.
        room: Option<(About, u32, Arc<Claim>)>,
    },
}

/// What a scene needs. Handles in it are positions in its own lists.
pub struct Catalog<'a> {
    pub library: &'a Library,
    pub meshes: Vec<MeshEntry<'a>>,
    /// With their names. That of the ground is empty: the kind of ground at a place is its name.
    pub materials: Vec<(String, Material)>,
    pub textures: Vec<(TextureEntry, TextureUse)>,
    /// The rules that `materials` have for light. A [`TechniqueId`] there is a position in this list, and what
    /// it names is one in the table of `techniques`.
    pub rules: Vec<usize>,
    /// Materials that a single lamp shines on.
    pub one_lamp: HashSet<MaterialId>,
    /// Names that something asked for and nothing has, with how often.
    pub missing: BTreeMap<String, u32>,
    /// How many places there are for meshes, once a renderer has got what was there at first. Meshes that are added
    /// after that wait in `late`, and take the places of those that nobody needs any more.
    places: Option<u32>,
    late: VecDeque<(MeshId, MeshEntry<'a>)>,
    free: Vec<MeshId>,
    /// Meshes that were bent for somebody, such as his face. There can be any number of them.
    bent: HashMap<MeshId, MeshKey>,
    mesh_ids: HashMap<MeshKey, MeshId>,
    material_ids: HashMap<(*const openwarband_assets::Material, bool), MaterialId>,
    texture_ids: HashMap<(PathBuf, bool, bool), TextureId>,
    pub(crate) remade: Remade,
}

impl<'a> Catalog<'a> {
    pub fn new(library: &'a Library) -> Self {
        Self::with(library, Packs::default())
    }

    /// One that takes what packs have before what the game has.
    pub fn with(library: &'a Library, packs: Packs) -> Self {
        Self {
            library,
            meshes: vec![],
            materials: vec![],
            textures: vec![],
            rules: vec![],
            one_lamp: HashSet::new(),
            missing: BTreeMap::new(),
            places: None,
            late: VecDeque::new(),
            free: vec![],
            bent: HashMap::new(),
            mesh_ids: HashMap::new(),
            material_ids: HashMap::new(),
            texture_ids: HashMap::new(),
            remade: Remade::new(packs),
        }
    }

    fn damaged(&mut self, error: &anyhow::Error) {
        *self.missing.entry(format!("damaged {error:#}")).or_default() += 1;
    }

    /// `None` for what the game's files do not have, which goes on the list. Other errors stay.
    pub fn found<T>(&mut self, result: openwarband_assets::Result<T>) -> Result<Option<T>> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(Error::Missing { kind, name }) => {
                *self.missing.entry(format!("{kind} {name}")).or_default() += 1;
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }

    pub fn made(&mut self, name: &str, content: MeshContent) -> MeshId {
        self.add_mesh(MeshEntry { name: name.into(), source: MeshSource::Made(content) })
    }

    pub fn mesh(&mut self, part: &Part<'a>) -> MeshId {
        self.placed_mesh(part, false)
    }

    /// A mesh for a place that mirrors, or for any other.
    pub fn placed_mesh(&mut self, part: &Part<'a>, turned: bool) -> MeshId {
        let (mesh, frame, mirror) = (part.mesh, part.frame, part.mirror);
        let material = self.library.material(mesh, &mesh.mesh.material);
        let even = material.is_ok_and(|material| material.flags & EVEN_LIGHT != 0);
        let fresh = self.remade.packs.instead(&mesh.mesh.material);
        let fresh = fresh.map(|used| Fresh { metres: used.what.metres });
        // Shapes are compared by the bits of their numbers.
        let bits = part.shape.iter().flat_map(|shape| shape.iter());
        let bits = bits.flat_map(|(time, share)| [*time as u32, share.to_bits()]).collect();
        let key: MeshKey = (mesh.mesh, frame, mirror, turned, bits);
        if let Some(id) = self.mesh_ids.get(&key) {
            return *id;
        }
        let shape = part.shape.clone();
        let is_bent = shape.is_some();
        let source = MeshSource::Game { mesh, frame, shape, mirror, even, turned, fresh };
        let id = self.add_mesh(MeshEntry { name: mesh.mesh.name.clone(), source });
        if is_bent {
            self.bent.insert(id, key.clone());
        }
        self.mesh_ids.insert(key, id);
        id
    }

    pub(crate) fn add_mesh(&mut self, entry: MeshEntry<'a>) -> MeshId {
        let Some(places) = &mut self.places else {
            self.meshes.push(entry);
            return MeshId(self.meshes.len() as u32 - 1);
        };
        let id = self.free.pop().unwrap_or_else(|| {
            *places += 1;
            MeshId(*places - 1)
        });
        self.late.push_back((id, entry));
        id
    }

    /// Whether this mesh was bent for somebody.
    pub(crate) fn is_bent(&self, mesh: MeshId) -> bool {
        self.bent.contains_key(&mesh)
    }

    /// Gives the place of a bent mesh to another one.
    fn forget(&mut self, mesh: MeshId) {
        if let Some(key) = self.bent.remove(&mesh) {
            self.mesh_ids.remove(&key);
            self.free.push(mesh);
        }
    }

    pub fn texture(&mut self, name: &str, usage: TextureUse) -> Result<Option<TextureId>> {
        self.read_as(name, usage, false)
    }

    /// The same for a texture that is a normal map.
    pub fn normal_map(&mut self, name: &str) -> Result<Option<TextureId>> {
        self.read_as(name, TextureUse::Data, true)
    }

    fn read_as(
        &mut self,
        name: &str,
        usage: TextureUse,
        slopes: bool,
    ) -> Result<Option<TextureId>> {
        let Some(path) = self.found(self.library.texture(name).map(Path::to_owned))? else {
            return Ok(None);
        };
        // Only packs tell the two apart.
        let slopes = slopes && self.remade.packs.texture(name).is_some();
        let key = (path, usage == TextureUse::Color, slopes);
        if let Some(id) = self.texture_ids.get(&key) {
            return Ok(Some(*id));
        }
        let entry = self.picture_instead(name, &key.0, slopes);
        self.textures.push((entry, usage));
        let id = TextureId(self.textures.len() as u32 - 1);
        self.texture_ids.insert(key, id);
        Ok(Some(id))
    }

    pub fn pixels(&mut self, size: [u32; 2], pixels: Vec<u8>, usage: TextureUse) -> TextureId {
        self.textures.push((TextureEntry::Pixels { size, pixels }, usage));
        TextureId(self.textures.len() as u32 - 1)
    }

    fn named(&mut self, name: Option<&String>, usage: TextureUse) -> Result<Option<TextureId>> {
        name.map_or(Ok(None), |name| self.texture(name, usage))
    }

    /// The material of a mesh, `worn` if people wear it. Plain where the files have none.
    pub fn material(&mut self, near: Located<'a>, name: &str, worn: bool) -> Result<MaterialId> {
        let Some(source) = self.found(self.library.material(near, name))? else {
            return Ok(self.add_material(name, Material::default()));
        };
        let key = (std::ptr::from_ref(source), worn);
        if let Some(&id) = self.material_ids.get(&key) {
            return Ok(id);
        }
        let instead = match worn {
            true => None,
            false => self.made_instead(source, &surface_of(source, worn)),
        };
        if let Some(id) = instead {
            self.material_ids.insert(key, id);
            return Ok(id);
        }
        let material = self.made_of(source, worn)?;
        let id = self.add_material(name, material);
        self.material_ids.insert(key, id);
        if self.library.technique(&source.shader).unwrap_or_default() == techniques::ONE_LAMP {
            self.one_lamp.insert(id);
        }
        Ok(id)
    }

    /// A material like that of this name, with another picture on it.
    pub fn painted(&mut self, name: &str, size: [u32; 2], pixels: Vec<u8>) -> Result<MaterialId> {
        let material = match self.library.any_material(name) {
            Some(source) => self.made_of(source, true)?,
            None => Material::default(),
        };
        self.textures.push((TextureEntry::Pixels { size, pixels }, TextureUse::Data));
        let base_color = Some(TextureId(self.textures.len() as u32 - 1));
        Ok(self.add_material(name, Material { base_color, ..material }))
    }

    /// What a material of the files says, `worn` if people wear it.
    pub fn made_of(
        &mut self,
        source: &openwarband_assets::Material,
        worn: bool,
    ) -> Result<Material> {
        let technique = self.library.technique(&source.shader).unwrap_or_default();
        let rule = techniques::known(technique).unwrap_or_else(|| {
            *self.missing.entry(format!("technique {technique}")).or_default() += 1;
            techniques::usual()
        });
        Ok(Material {
            // The rules work with the numbers of textures.
            base_color: self.named(source.diffuse.as_ref(), TextureUse::Data)?,
            normal: match &source.normal {
                Some(name) => self.normal_map(name)?,
                None => None,
            },
            specular: self.named(source.specular.as_ref(), TextureUse::Data)?,
            technique: Some(Technique {
                id: self.rule(rule),
                second: self.named(source.second.as_ref(), TextureUse::Data)?,
                around: self.named(source.environment.as_ref(), TextureUse::Data)?,
                gloss: source.specular_color,
                power: source.gloss,
                after: techniques::after(rule),
            }),
            ..surface_of(source, worn)
        })
    }

    /// The material of a mesh once for each picture of its normal map, if that moves. The first is `material`.
    pub fn moving(
        &mut self,
        near: Located<'a>,
        name: &str,
        material: MaterialId,
    ) -> Result<Vec<MaterialId>> {
        let normal = self.library.material(near, name).ok().and_then(|found| found.normal.as_ref());
        self.moved_by(normal, material)
    }

    /// The same for the normal map of this name.
    pub fn moved_by(
        &mut self,
        normal: Option<&String>,
        material: MaterialId,
    ) -> Result<Vec<MaterialId>> {
        let frames = normal.map_or(vec![], |name| self.library.texture_frames(name));
        let mut all = vec![material];
        for frame in frames.iter().skip(1) {
            let normal = self.normal_map(frame)?;
            let (name, plain) = self.materials[material.0 as usize].clone();
            all.push(self.add_material(&name, Material { normal, ..plain }));
        }
        Ok(all)
    }

    /// Settles how large the textures of packs may be, from this one on, so that all of them find room. Those that
    /// are in memory already make place for the others.
    fn make_room(&mut self, from: usize) {
        let (packs, account) = (&self.remade.packs, &self.remade.account);
        let (mut held, mut files) = (vec![], vec![]);
        for (at, (entry, _)) in self.textures.iter().enumerate().skip(from) {
            match entry {
                TextureEntry::Remade { held: own, reads } => held.push((at, own.clone(), *reads)),
                TextureEntry::Instead { path, reads, .. } => {
                    files.extend(picture::about(path, *reads).ok().map(|about| (at, about)));
                }
                TextureEntry::File(_) | TextureEntry::Pixels { .. } => {}
            }
        }
        let own: u64 = held.iter().map(|(_, held, _)| held.claim.bytes()).sum();
        let room = packs.room.saturating_sub(account.taken().saturating_sub(own));
        let known = held.iter().map(|(_, held, _)| About::of(&held.image));
        let known: Vec<_> = known.chain(files.iter().map(|(_, about)| *about)).collect();
        let sides = picture::fit(&known, packs.side, room);
        let large = held
            .into_iter()
            .zip(&sides)
            .filter(|((_, held, _), side)| About::of(&held.image).longest() > **side);
        let small = remade::on_threads(large.collect(), |((at, held, reads), side)| {
            let image = picture::smaller(&held.image, reads, *side);
            let (claim, whole) = (held.claim.clone(), held.whole);
            (at, reads, Held { image, claim, whole })
        });
        for (at, reads, held) in small {
            let (claim, bytes) = (held.claim.clone(), held.image.bytes());
            // The large one goes before its room is given back.
            self.textures[at].0 = TextureEntry::Remade { held: Arc::new(held), reads };
            claim.settle(bytes);
        }
        let abouts: Vec<_> = files.iter().map(|(_, about)| *about).collect();
        let claims = account.claim(&abouts, packs.side, packs.room);
        for ((at, about), (side, claim)) in files.into_iter().zip(claims) {
            if let TextureEntry::Instead { room, .. } = &mut self.textures[at].0 {
                *room = Some((about, side, Arc::new(claim)));
            }
        }
        let is_smaller = |(entry, _): &&(TextureEntry, TextureUse)| match entry {
            TextureEntry::Remade { held, .. } => About::of(&held.image).longest() < held.whole,
            TextureEntry::Instead { room: Some((about, side, _)), .. } => about.longest() > *side,
            _ => false,
        };
        self.remade.report.smaller += self.textures[from..].iter().filter(is_smaller).count();
    }

    /// A texture for whoever reads it. One that a pack has is unpacked in memory, and nobody needs it there after that.
    fn hand_out(&mut self, at: usize) -> (TextureEntry, TextureUse) {
        let (entry, usage) = &mut self.textures[at];
        let nothing = TextureEntry::Pixels { size: [0; 2], pixels: vec![] };
        let entry = match entry {
            TextureEntry::Remade { .. } => std::mem::replace(entry, nothing),
            _ => entry.clone(),
        };
        (entry, *usage)
    }

    /// The place of a rule in the list of this catalog.
    pub fn rule(&mut self, rule: usize) -> TechniqueId {
        let known = self.rules.iter().position(|known| *known == rule);
        TechniqueId(known.unwrap_or_else(|| {
            self.rules.push(rule);
            self.rules.len() - 1
        }) as u32)
    }

    pub fn add_material(&mut self, name: &str, material: Material) -> MaterialId {
        self.materials.push((name.to_owned(), material));
        MaterialId(self.materials.len() as u32 - 1)
    }
}

/// What can be seen through a material, and nothing else about it.
pub fn surface_of(source: &openwarband_assets::Material, worn: bool) -> Material {
    // Alpha test references of the three margins that a material can ask for.
    let cutoff = [None, Some(8.0), Some(136.0), Some(251.0)][(source.flags >> 12 & 3) as usize];
    Material {
        alpha: match (source.flags >> 8 & 7, cutoff) {
            // Clothes blend at their hems. As masks they still hide what is behind them, and
            // temporal antialiasing smooths the hem.
            (1, _) if worn => Alpha::Mask(0.5),
            // Coarse levels of weapons and shields, whose alpha has nothing to do with it.
            (1, None) if source.flags & COARSE != 0 => Alpha::Opaque,
            (1, _) => Alpha::Blend,
            (2 | 4, _) => Alpha::Add,
            (3, _) => Alpha::Multiply,
            (_, Some(cutoff)) => Alpha::Mask(cutoff / 256.0),
            _ => Alpha::Opaque,
        },
        margin: cutoff.map_or(0.0, |cutoff| cutoff / 256.0),
        writes_depth: source.flags & 8 == 0,
        ..Material::default()
    }
}

/// How long loading took, and how much there was.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct LoadReport {
    pub meshes: usize,
    pub triangles: usize,
    pub materials: usize,
    pub textures: usize,
    pub megabytes: f64,
    /// Frames that the uploads were spread over.
    pub frames: u32,
    /// Milliseconds from the start until everything was there.
    pub milliseconds: f64,
    /// The longest that the calling thread worked on uploads in one frame.
    pub longest_frame: f64,
    pub threads: usize,
    /// What packs have in place of things of the game.
    #[serde(skip_serializing_if = "FromPacks::is_empty")]
    pub remaster: FromPacks,
}

/// A scene's resources on a renderer, in the order of its catalog.
#[derive(Default)]
pub struct Loaded {
    pub meshes: Vec<MeshId>,
    pub spheres: Vec<Sphere>,
    pub materials: Vec<MaterialId>,
    pub textures: Vec<TextureId>,
    /// Meshes that somebody wants to have, and what there is to say about their textures.
    pub contents: Vec<Option<Arc<MeshContent>>>,
    pub kept: Vec<Option<Kept>>,
    /// The room that textures of packs take.
    claims: Vec<Arc<Claim>>,
    /// In place of textures that could not be read, or are not there yet.
    white: Option<TextureId>,
    /// The rules for light that the renderer knows, by their numbers in `techniques`.
    ready: BTreeMap<usize, TechniqueId>,
    /// Meshes that are there. Until then their places hold the one that shows nothing.
    there: Vec<bool>,
    nothing: Option<MeshId>,
    /// Textures that are being read, meshes that are being made, and those who do both.
    reading: HashSet<usize>,
    making: HashSet<MeshId>,
    readers: Option<Readers>,
    pub report: LoadReport,
}

/// What [`Readers`] do: a texture for its place, or a mesh for its own.
enum Asked {
    Texture(usize, TextureEntry, TextureUse),
    Mesh(MeshId, Remake),
}

/// The place of something that is done.
enum Place {
    Texture(usize),
    Mesh(MeshId),
}

/// Threads that read textures and make meshes while pictures go on.
struct Readers {
    asked: mpsc::Sender<Asked>,
    done: mpsc::Receiver<(Place, Result<Done>)>,
}

impl Readers {
    fn new() -> Self {
        let (asked, jobs) = mpsc::channel::<Asked>();
        let jobs = Arc::new(Mutex::new(jobs));
        let threads = std::thread::available_parallelism().map_or(1, usize::from).clamp(2, 5) - 1;
        // What is ready does not pile up while there is no time for it.
        let (sender, done) = mpsc::sync_channel(threads);
        for _ in 0..threads {
            let (jobs, sender) = (jobs.clone(), sender.clone());
            // They end when nobody can ask them any more.
            std::thread::spawn(move || {
                let next = || jobs.lock().ok()?.recv().ok();
                while let Some(asked) = next() {
                    let done = match asked {
                        Asked::Texture(at, texture, usage) => {
                            (Place::Texture(at), read(texture, usage))
                        }
                        Asked::Mesh(id, remake) => {
                            let content = remake.content();
                            let sphere = content.sphere();
                            (Place::Mesh(id), Ok(Done::Mesh(content, sphere)))
                        }
                    };
                    if sender.send(done).is_err() {
                        break;
                    }
                }
            });
        }
        Self { asked, done }
    }
}

impl Loaded {
    pub fn destroy(self, renderer: &mut Renderer) -> openwarband_render::Result<()> {
        self.materials.into_iter().try_for_each(|id| renderer.destroy_material(id))?;
        let textures = self.textures.into_iter().filter(|&id| Some(id) != self.white);
        textures.chain(self.white).try_for_each(|id| renderer.destroy_texture(id))?;
        let meshes = self.meshes.into_iter().filter(|&id| Some(id) != self.nothing);
        meshes.chain(self.nothing).try_for_each(|id| renderer.destroy_mesh(id))
    }

    /// Whether something with this mesh and this material can be drawn as it should be.
    pub(crate) fn has(&self, mesh: MeshId, material: MaterialId) -> bool {
        self.has_mesh(mesh) && (material.0 as usize) < self.materials.len()
    }

    /// The same draw with the mesh and the material that the renderer has for it.
    pub(crate) fn ready(&self, draw: Draw) -> Draw {
        let (mesh, material) = (draw.mesh.0 as usize, draw.material.0 as usize);
        Draw { mesh: self.meshes[mesh], material: self.materials[material], ..draw }
    }

    pub(crate) fn has_mesh(&self, mesh: MeshId) -> bool {
        self.there.get(mesh.0 as usize) == Some(&true)
    }

    /// Gets what the catalog has got since the last time. `until` is when the calling thread has to be back; it
    /// makes one more thing then at most. Without it, everything is waited for. True once nothing is missing.
    pub(crate) fn catch_up(
        &mut self,
        renderer: &mut Renderer,
        catalog: &mut Catalog,
        until: Option<Instant>,
    ) -> Result<bool> {
        let white = self.white.context("nothing has been loaded")?;
        if until.is_none() {
            // Whoever comes later may need any of the rules, and a picture has no time to make them.
            let has_packs = !catalog.remade.packs.is_empty();
            self.ready.extend(techniques::ready(renderer, &techniques::all(has_packs))?);
            if has_packs {
                self.warm_up(renderer)?;
            }
        }
        let new = self.textures.len()..catalog.textures.len();
        if !new.is_empty() {
            catalog.make_room(new.start);
        }
        for at in new {
            let (texture, usage) = catalog.hand_out(at);
            self.textures.push(white);
            self.kept.push(None);
            self.reading.insert(at);
            let readers = self.readers.get_or_insert_with(Readers::new);
            _ = readers.asked.send(Asked::Texture(at, texture, usage));
        }
        let is_time = || until.is_none_or(|until| Instant::now() < until);
        while is_time()
            && let Some((id, MeshEntry { name, source })) = catalog.late.pop_front()
        {
            self.make_place(renderer, id)?;
            if let (MeshSource::Remade(remake), Some(_)) = (&source, until) {
                // It takes longer than a picture has time for.
                self.making.insert(id);
                let readers = self.readers.get_or_insert_with(Readers::new);
                _ = readers.asked.send(Asked::Mesh(id, remake.clone()));
                continue;
            }
            let made = source.content().with_context(|| format!("mesh {name}"));
            self.put(renderer, catalog, id, made.map(|content| (content.sphere(), content)));
        }
        while !(self.reading.is_empty() && self.making.is_empty()) && is_time() {
            let Some(readers) = &self.readers else { break };
            let done = match until {
                None => readers.done.recv().ok(),
                Some(_) => readers.done.try_recv().ok(),
            };
            let Some((place, done)) = done else { break };
            match (place, done) {
                (Place::Mesh(id), done) => {
                    self.making.remove(&id);
                    let made = done.and_then(|done| match done {
                        Done::Mesh(content, sphere) => Ok((sphere, content)),
                        _ => anyhow::bail!("a texture is no mesh"),
                    });
                    self.put(renderer, catalog, id, made);
                }
                (Place::Texture(at), done) => {
                    self.reading.remove(&at);
                    let told = &mut catalog.remade.report;
                    match done.and_then(|done| self.texture(renderer, done, told)) {
                        Ok((texture, kept)) => {
                            (self.textures[at], self.kept[at]) = (texture, Some(kept));
                        }
                        Err(error) => catalog.damaged(&error),
                    }
                }
            }
        }
        while self.materials.len() < catalog.materials.len() && is_time() {
            let material = &catalog.materials[self.materials.len()].1;
            if textures_of(material).any(|texture| self.reading.contains(&(texture.0 as usize))) {
                break;
            }
            if let Some(technique) = material.technique {
                let rule = catalog.rules[technique.id.0 as usize];
                if !self.ready.contains_key(&rule) {
                    self.ready.extend(techniques::ready(renderer, &[rule].into())?);
                }
            }
            let material = finished(material, &self.textures, &self.ready, &catalog.rules);
            self.materials.push(renderer.create_material(&material)?);
        }
        Ok(!self.is_behind(catalog))
    }

    /// Whether the catalog has something that is not here yet.
    pub(crate) fn is_behind(&self, catalog: &Catalog) -> bool {
        !(self.reading.is_empty() && self.making.is_empty() && catalog.late.is_empty())
            || self.textures.len() < catalog.textures.len()
            || self.materials.len() < catalog.materials.len()
    }

    /// Lets the graphics card translate the rules for materials of packs. It does that when the first material needs
    /// one, which takes it half a second.
    fn warm_up(&self, renderer: &mut Renderer) -> Result<()> {
        for (rule, id) in &self.ready {
            if !techniques::takes_light(*rule) {
                continue;
            }
            for (alpha, two_sided) in
                [Alpha::Opaque, Alpha::Mask(0.5)].into_iter().flat_map(|a| [(a, false), (a, true)])
            {
                let technique = Technique {
                    id: *id,
                    second: None,
                    around: None,
                    gloss: [0.0; 3],
                    power: 0.0,
                    after: false,
                };
                let technique = Some(technique);
                let own = Material { alpha, two_sided, technique, ..Material::default() };
                let own = renderer.create_material(&own)?;
                renderer.destroy_material(own)?;
            }
        }
        Ok(())
    }

    /// Makes a place for a mesh that is still to come. Until then it shows nothing.
    fn make_place(&mut self, renderer: &mut Renderer, id: MeshId) -> Result<()> {
        let at = id.0 as usize;
        if self.meshes.len() <= at {
            let nothing = self.nothing(renderer)?;
            self.meshes.resize(at + 1, nothing);
            self.spheres.resize(at + 1, Sphere::default());
            self.contents.resize(at + 1, None);
            self.there.resize(at + 1, false);
        }
        Ok(())
    }

    /// Puts a mesh into its place. One that is damaged shows nothing, and nobody waits for it.
    fn put(
        &mut self,
        renderer: &mut Renderer,
        catalog: &mut Catalog,
        id: MeshId,
        made: Result<(Sphere, MeshContent)>,
    ) {
        let at = id.0 as usize;
        match made.and_then(|(sphere, content)| Ok((create(renderer, &content)?, sphere))) {
            Ok(made) => (self.meshes[at], self.spheres[at]) = made,
            Err(error) => catalog.damaged(&error),
        }
        self.there[at] = true;
    }

    /// The mesh that shows nothing.
    fn nothing(&mut self, renderer: &mut Renderer) -> Result<MeshId> {
        if let Some(nothing) = self.nothing {
            return Ok(nothing);
        }
        let nothing = MeshData {
            vertices: &[vertex(Vec3::ZERO, Vec3::Z, [0.0; 2]); 3],
            indices: Indices::U16(&[0, 1, 2]),
            dynamic: false,
        };
        let nothing = renderer.create_mesh(&nothing)?;
        self.nothing = Some(nothing);
        Ok(nothing)
    }

    fn texture(
        &mut self,
        renderer: &mut Renderer,
        done: Done,
        told: &mut FromPacks,
    ) -> Result<(TextureId, Kept)> {
        match done {
            Done::Original(bytes, small, usage, why) => {
                why.into_iter().for_each(|why| told.tell(why));
                self.texture(renderer, Done::Texture(bytes, small, usage), told)
            }
            Done::Remade(held, small, usage) => {
                let texture = upload(renderer, &held.image, usage, told)?;
                self.report.megabytes += held.image.bytes() as f64 / 1e6;
                self.claims.push(held.claim.clone());
                Ok((texture, Kept::Small(small)))
            }
            Done::Texture(bytes, small, usage) => {
                let texture = renderer.create_texture(TextureSource::Dds(&bytes), usage)?;
                self.report.megabytes += bytes.len() as f64 / 1e6;
                Ok((texture, Kept::Small(small)))
            }
            Done::Pixels(size, pixels, usage) => {
                let format = PixelFormat::Rgba8;
                let texture = TextureSource::Pixels { size, format, levels: &[&pixels] };
                let texture = renderer.create_texture(texture, usage)?;
                self.report.megabytes += pixels.len() as f64 / 1e6;
                Ok((texture, Kept::Pixels { size, pixels }))
            }
            Done::Mesh(..) => anyhow::bail!("a mesh is no texture"),
        }
    }

    /// Frees a bent mesh that nobody needs any more, so that another one can have its place.
    pub(crate) fn forget(
        &mut self,
        renderer: &mut Renderer,
        catalog: &mut Catalog,
        mesh: MeshId,
    ) -> Result<()> {
        let at = mesh.0 as usize;
        if !catalog.is_bent(mesh) || self.there.get(at) != Some(&true) {
            return Ok(());
        }
        let nothing = self.nothing(renderer)?;
        let own = std::mem::replace(&mut self.meshes[at], nothing);
        self.there[at] = false;
        catalog.forget(mesh);
        if own != nothing {
            renderer.destroy_mesh(own)?;
        }
        Ok(())
    }
}

fn create(renderer: &mut Renderer, content: &MeshContent) -> Result<MeshId> {
    let data = MeshData {
        vertices: &content.vertices,
        indices: Indices::U32(&content.indices),
        dynamic: false,
    };
    Ok(renderer.create_mesh(&data)?)
}

/// Puts a texture of a pack on the graphics card, and says why if the original is there in place of it.
fn upload(
    renderer: &mut Renderer,
    image: &Image,
    usage: TextureUse,
    told: &mut FromPacks,
) -> Result<TextureId> {
    let levels: Vec<&[u8]> = image.levels.iter().map(Vec::as_slice).collect();
    let (size, format) = (image.size, image.format);
    let texture = TextureSource::Pixels { size, format, levels: &levels };
    let texture = renderer.create_texture(texture, usage)?;
    told.megabytes += image.bytes() as f64 / 1e6;
    Ok(texture)
}

/// The textures that a material names.
fn textures_of(material: &Material) -> impl Iterator<Item = TextureId> {
    let own = [material.base_color, material.normal, material.specular, material.emission_map];
    let technique = material.technique.map(|own| [own.second, own.around]);
    let cover = material.cover.map(|cover| {
        let surfaces = cover.surfaces.into_iter().flatten();
        surfaces.flat_map(|own| [Some(own.base_color), own.normal]).chain([Some(cover.mask)])
    });
    own.into_iter()
        .chain(technique.into_iter().flatten())
        .chain(cover.into_iter().flatten())
        .flatten()
}

/// A material of a catalog with what the renderer has made of its textures and its rule.
fn finished(
    material: &Material,
    textures: &[TextureId],
    ready: &BTreeMap<usize, TechniqueId>,
    rules: &[usize],
) -> Material {
    let made = |id: Option<TextureId>| id.map(|id| textures[id.0 as usize]);
    let cover = material.cover.map(|cover| Cover {
        mask: textures[cover.mask.0 as usize],
        surfaces: cover.surfaces.map(|surface| {
            surface.map(|surface| CoverSurface {
                base_color: textures[surface.base_color.0 as usize],
                normal: made(surface.normal),
                ..surface
            })
        }),
        ..cover
    });
    Material {
        base_color: made(material.base_color),
        normal: made(material.normal),
        specular: made(material.specular),
        emission_map: made(material.emission_map),
        cover,
        technique: material.technique.map(|technique| Technique {
            id: ready[&rules[technique.id.0 as usize]],
            second: made(technique.second),
            around: made(technique.around),
            ..technique
        }),
        ..*material
    }
}

enum Job<'a> {
    Mesh(MeshEntry<'a>),
    Texture(TextureEntry, TextureUse),
}

enum Done {
    Mesh(MeshContent, Sphere),
    Texture(Vec<u8>, Small, TextureUse),
    /// From a pack, and why the original is there in place of it.
    Remade(Arc<Held>, Small, TextureUse),
    /// A file of the game, since the one that a pack has in its place cannot be used.
    Original(Vec<u8>, Small, TextureUse, Option<Words>),
    Pixels([u32; 2], Vec<u8>, TextureUse),
}

impl Job<'_> {
    fn run(self) -> Result<Done> {
        match self {
            Self::Mesh(MeshEntry { name, source }) => {
                let content = source.content().with_context(|| format!("mesh {name}"))?;
                let sphere = content.sphere();
                Ok(Done::Mesh(content, sphere))
            }
            Self::Texture(texture, usage) => read(texture, usage),
        }
    }
}

fn read(texture: TextureEntry, usage: TextureUse) -> Result<Done> {
    match texture {
        TextureEntry::Pixels { size, pixels } => Ok(Done::Pixels(size, pixels, usage)),
        TextureEntry::Remade { held, .. } => {
            let small = Small::new(&held.image, usage);
            Ok(Done::Remade(held, small, usage))
        }
        TextureEntry::Instead { path, reads, original, room } => {
            let read = match room {
                None => Err(picture::about(&path, reads).err()),
                Some((about, side, claim)) => {
                    let image = picture::read(&path, reads, side);
                    image.map(|image| (image, claim, about.longest())).map_err(Some)
                }
            };
            match read {
                Ok((image, claim, whole)) => {
                    claim.settle(image.bytes());
                    let small = Small::new(&image, usage);
                    let held = Arc::new(Held { image, claim, whole });
                    Ok(Done::Remade(held, small, usage))
                }
                Err(why) => {
                    let bytes = std::fs::read(&original)?;
                    let small = Small::new(&Image::dds(&bytes)?, usage);
                    Ok(Done::Original(bytes, small, usage, why))
                }
            }
        }
        TextureEntry::File(path) => {
            let bytes = std::fs::read(&path);
            let bytes = bytes.with_context(|| format!("texture {}", path.display()))?;
            // Damaged files are found here, where nobody waits.
            let image = Image::dds(&bytes);
            let image = image.with_context(|| format!("texture {}", path.display()))?;
            Ok(Done::Texture(bytes, Small::new(&image, usage), usage))
        }
    }
}

/// How the uploads are spread.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// Time of the calling thread for each frame. A single large texture may take longer.
    pub per_frame: Duration,
}

/// Loads everything in a catalog, and keeps the meshes that `wanted` names. `frame` runs whenever a
/// frame's share of the uploads is done, hears how much is there, from 0 to 1, and may draw it. Files
/// that are damaged go on the list of what is missing.
pub fn load(
    renderer: &mut Renderer,
    catalog: &mut Catalog,
    wanted: &HashSet<MeshId>,
    pace: Pace,
    mut frame: impl FnMut(&mut Renderer, f32) -> Result<()>,
) -> Result<Loaded> {
    let start = Instant::now();
    let white = renderer.create_texture(
        TextureSource::Pixels { size: [1, 1], format: PixelFormat::Rgba8, levels: &[&[255; 4]] },
        TextureUse::Color,
    )?;
    catalog.make_room(0);
    catalog.remade.forget();
    let textures = catalog.textures.len();
    let hand_out = |at| {
        let (texture, usage) = catalog.hand_out(at);
        Job::Texture(texture, usage)
    };
    let mut jobs: Vec<_> = (0..textures).map(hand_out).collect();
    jobs.extend(catalog.meshes.drain(..).map(Job::Mesh));
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let mut report = LoadReport {
        meshes: jobs.len() - textures,
        materials: catalog.materials.len(),
        textures,
        threads,
        ..Default::default()
    };
    let count = jobs.len().max(1);
    let jobs = Mutex::new(jobs.into_iter().enumerate());
    let mut out = Loaded::default();
    let mut meshes = vec![];
    // Few enough that finished work does not pile up in memory while the calling thread is behind.
    let (sender, receiver) = mpsc::sync_channel(threads * 4);
    let (missing, told) = (&mut catalog.missing, &mut catalog.remade.report);
    std::thread::scope(|scope| -> Result<()> {
        for _ in 0..threads {
            let (sender, jobs) = (sender.clone(), &jobs);
            scope.spawn(move || {
                let next = || jobs.lock().ok()?.next();
                while let Some((i, job)) = next() {
                    let texture = matches!(job, Job::Texture(..));
                    // The other end goes away when something failed.
                    if sender.send((i, texture, job.run())).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut spent = Duration::ZERO;
        let mut close = |spent: &mut Duration, renderer: &mut Renderer, next: usize| {
            report.longest_frame = report.longest_frame.max(spent.as_secs_f64() * 1000.0);
            report.frames += 1;
            *spent = Duration::ZERO;
            frame(renderer, next as f32 / count as f32)
        };
        // Handles come out in the order of the catalog, whichever thread is first. They decide on
        // the order of draws, and so on which of two surfaces in the same place is seen.
        let mut early = BTreeMap::new();
        let mut next = 0;
        for (i, texture, done) in receiver {
            early.insert(i, (texture, done));
            while let Some((texture, done)) = early.remove(&next) {
                next += 1;
                let begin = Instant::now();
                match done {
                    Ok(Done::Mesh(content, sphere)) => {
                        let data = MeshData {
                            vertices: &content.vertices,
                            indices: Indices::U32(&content.indices),
                            dynamic: false,
                        };
                        meshes.push(Some(renderer.create_mesh(&data)?));
                        out.spheres.push(sphere);
                        report.triangles += content.indices.len() / 3;
                        let bytes = size_of_val(&content.vertices[..]) + content.indices.len() * 4;
                        report.megabytes += bytes as f64 / 1e6;
                        let id = MeshId(out.contents.len() as u32);
                        out.contents.push(wanted.contains(&id).then(|| Arc::new(content)));
                    }
                    Ok(Done::Texture(bytes, small, usage)) => {
                        out.kept.push(Some(Kept::Small(small)));
                        let texture = TextureSource::Dds(&bytes);
                        out.textures.push(renderer.create_texture(texture, usage)?);
                        report.megabytes += bytes.len() as f64 / 1e6;
                    }
                    Ok(Done::Original(bytes, small, usage, why)) => {
                        why.into_iter().for_each(|why| told.tell(why));
                        out.kept.push(Some(Kept::Small(small)));
                        let texture = TextureSource::Dds(&bytes);
                        out.textures.push(renderer.create_texture(texture, usage)?);
                        report.megabytes += bytes.len() as f64 / 1e6;
                    }
                    Ok(Done::Remade(held, small, usage)) => {
                        out.kept.push(Some(Kept::Small(small)));
                        out.textures.push(upload(renderer, &held.image, usage, told)?);
                        report.megabytes += held.image.bytes() as f64 / 1e6;
                        out.claims.push(held.claim.clone());
                    }
                    Ok(Done::Pixels(size, pixels, usage)) => {
                        let format = PixelFormat::Rgba8;
                        let texture = TextureSource::Pixels { size, format, levels: &[&pixels] };
                        out.textures.push(renderer.create_texture(texture, usage)?);
                        report.megabytes += pixels.len() as f64 / 1e6;
                        out.kept.push(Some(Kept::Pixels { size, pixels }));
                    }
                    Err(error) => {
                        *missing.entry(format!("damaged {error:#}")).or_default() += 1;
                        if texture {
                            out.textures.push(white);
                            out.kept.push(None);
                        } else {
                            meshes.push(None);
                            out.contents.push(None);
                            out.spheres.push(Sphere::default());
                        }
                    }
                }
                spent += begin.elapsed();
                if spent >= pace.per_frame {
                    close(&mut spent, renderer, next)?;
                }
            }
        }
        close(&mut spent, renderer, next)
    })?;
    // A mesh that could not be read is drawn as nothing.
    for mesh in meshes {
        let mesh = mesh.map_or_else(|| out.nothing(renderer), Ok)?;
        out.meshes.push(mesh);
    }
    out.there = vec![true; out.meshes.len()];
    catalog.places = Some(out.meshes.len() as u32);
    out.ready = techniques::ready(renderer, &catalog.rules.iter().copied().collect())?
        .into_iter()
        .collect();
    for (_, material) in &catalog.materials {
        let material = finished(material, &out.textures, &out.ready, &catalog.rules);
        out.materials.push(renderer.create_material(&material)?);
    }
    out.white = Some(white);
    report.milliseconds = start.elapsed().as_secs_f64() * 1000.0;
    report.remaster = catalog.remade.report.clone();
    out.report = report;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_texture_repeats_as_often_as_its_material_says() {
        // Two metres wide with four repeats, and one metre high with two.
        let corners = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]];
        let corner = |[x, y]: [f32; 2]| vertex(Vec3::new(x, y, 0.0), Vec3::Z, [x * 2.0, y * 2.0]);
        let mut wall =
            MeshContent { vertices: corners.map(corner).to_vec(), indices: vec![0, 1, 2, 0, 2, 3] };
        wall.repeat_every(2.0);
        assert_eq!(wall.vertices[2].uv, [1.0, 0.5]);
        // One without any size in the texture stays as it is.
        wall.vertices.iter_mut().for_each(|vertex| vertex.uv = [0.25; 2]);
        wall.repeat_every(2.0);
        assert_eq!(wall.vertices[2].uv, [0.25; 2]);
    }
}
