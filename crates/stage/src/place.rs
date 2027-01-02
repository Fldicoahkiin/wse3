//! Puts up what a scene file lists: the room or the ground, props, items, plants and lights.

use crate::{
    air::Sways,
    flames::Source,
    grass,
    ground::{self, Heights, Soils, Surface},
    resources::{Catalog, MeshContent, vertex},
    scene::Place,
};
use anyhow::{Context, Result};
use glam::{Affine3A, Mat3, Vec2, Vec3};
use openwarband_assets::{DayTime, Library, Object, ObjectKind, Part, PropLight, Sky};
use openwarband_render::{Light, LightKind, Material, MaterialId, MeshId};
use serde::Serialize;
use std::{collections::BTreeSet, f32::consts::PI, sync::Arc};

/// Something that does not move.
pub struct Static {
    pub place: Affine3A,
    /// Levels of detail by number, from 0 for the finest to 4. Some are missing.
    pub levels: Levels,
    /// Not for grass, which nobody can touch.
    pub solid: bool,
    /// It is among the shadows of the scene.
    pub casts: bool,
    /// Its place in the file of the scene, if it is from there.
    pub thing: Option<usize>,
    /// Wind moves it, if there is some.
    pub sways: Option<Sways>,
}

/// Meshes and materials for each level of detail that something has.
pub type Levels = Vec<(usize, Vec<(MeshId, MaterialId)>)>;

impl Static {
    /// Something that looks the same from everywhere.
    pub fn plain(place: Affine3A, parts: Vec<(MeshId, MaterialId)>) -> Self {
        let levels = vec![(0, parts)];
        Self { place, levels, solid: true, casts: true, thing: None, sways: None }
    }
}

/// Where a scene says that people start.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub number: u32,
    pub position: Vec3,
    pub front: Vec3,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PlaceReport {
    pub scene: String,
    pub indoors: bool,
    pub props: u32,
    pub items: u32,
    pub plants: u32,
    /// Tufts that grow by themselves, and are in no file.
    pub grass: u32,
    /// Barriers and the like, which only the scene editor shows.
    pub invisible: u32,
    pub lights: u32,
    /// Flames, smoke and the like, and how many of them are drawn.
    pub particles: u32,
    pub particles_drawn: u32,
    /// The code that the ground is made from.
    pub ground: String,
    /// Things that had to be guessed or left out.
    pub notes: Vec<String>,
}

pub struct Placed {
    /// The scene as it was when all of this was put up.
    pub site: openwarband_assets::Scene,
    pub statics: Vec<Static>,
    pub lights: Vec<Light>,
    /// Flames, smoke and the like.
    pub sources: Vec<Source>,
    pub heights: Option<Heights>,
    /// Height of level water.
    pub water: Option<f32>,
    /// Its material for each picture of the waves, which follow each other. The first one is that of the mesh.
    pub waves: Vec<MaterialId>,
    /// What is painted on it.
    pub soils: Soils,
    pub entries: Vec<Entry>,
    /// Meshes and places of props, which nobody can stand in.
    pub obstacles: Vec<(String, Affine3A)>,
    pub report: PlaceReport,
}

/// The sky for an hour of a day, with a high range if there is one. `clouds` go from 0 to 100, of which 100 is
/// the second degree of the table. The third is for rain and storms.
pub fn sky(skies: &[Sky], hour: u32, clouds: u32) -> Option<&Sky> {
    let time = match hour {
        7..=17 => DayTime::Day,
        5 | 6 | 18 | 19 => DayTime::Dawn,
        _ => DayTime::Night,
    };
    let wanted = (clouds.min(100) + 25) / 50;
    let fits = |sky: &&Sky| sky.time() == time;
    skies.iter().filter(fits).min_by_key(|sky| (sky.clouds().abs_diff(wanted), !sky.hdr()))
}

/// Towards the sun of a sky. The heading runs from +X to +Y: at noon the game's sun stands towards
/// -X, which is where its shadows say it is, and its heading is 179 degrees.
pub fn towards_sun(sky: &Sky) -> Vec3 {
    let (heading, altitude) = (sky.sun_heading.to_radians(), sky.sun_altitude.to_radians());
    let flat = Vec2::from_angle(heading) * altitude.cos();
    flat.extend(altitude.sin())
}

pub(crate) fn placement(object: &Object) -> Affine3A {
    let [right, front, up] = object.axes.map(Vec3::from);
    let [x, y, z] = object.scale;
    let axes = Mat3::from_cols(right * x, front * y, up * z);
    Affine3A::from_mat3_translation(axes, object.position.into())
}

/// The mesh of level water, and the materials that `sf_muddy_water` chooses between.
const WATER_PLANE: &str = "water_plane";
const WATER: &str = "water_river";
const MUDDY_WATER: &str = "river_mud";
/// Metres on which the waves repeat, as on `water_plane`.
pub(crate) const WAVES: f32 = 20.0;

/// How far a lamp reaches for each whole of red, green and blue, in metres.
const REACH: f32 = 10.0;

/// A lamp of a prop. A white surface that faces a light of 1 from a metre away shows 1.
pub fn lamp(place: &Affine3A, light: &PropLight, bright: f32) -> Light {
    // The offset is in metres, whatever the scale of the prop.
    let axes = [place.matrix3.x_axis, place.matrix3.y_axis, place.matrix3.z_axis];
    let [x, y, z] = axes.map(|axis| Vec3::from(axis).normalize_or_zero());
    let offset = x * light.offset[0] + y * light.offset[1] + z * light.offset[2];
    let color = light.color.map(|c| c * bright);
    Light {
        kind: LightKind::Point,
        place: (Vec3::from(place.translation) + offset).into(),
        color: color.map(|c| c * PI),
        range: color.iter().sum::<f32>() * REACH,
        casts_shadow: false,
    }
}

/// Operations that the start-up scripts of all props run together. The largest scenes of the game need
/// some thousands.
const MOST_OPERATIONS: usize = 1_000_000;

struct Site<'c, 'a> {
    catalog: &'c mut Catalog<'a>,
    out: Placed,
    /// Operations that scripts may still run.
    operations: usize,
    /// The place in the file of what is put up now.
    thing: Option<usize>,
}

/// A mesh of the game with its levels of detail, or nothing if there is no such mesh. `turned` is for places
/// that mirror.
pub(crate) fn levels(catalog: &mut Catalog, name: &str, turned: bool) -> Result<Option<Levels>> {
    levels_as(catalog, name, turned, (None, &[]))
}

/// The same at one of its frames, and with other materials for some of its parts.
pub(crate) fn levels_as(
    catalog: &mut Catalog,
    name: &str,
    turned: bool,
    (frame, paints): (Option<i32>, &[(i64, Arc<str>)]),
) -> Result<Option<Levels>> {
    if frame.is_none()
        && paints.is_empty()
        && let Some(remade) = catalog.remade_levels(name, turned)
    {
        return Ok(Some(remade));
    }
    let library = catalog.library;
    let Some(found) = catalog.found(library.levels(name))? else { return Ok(None) };
    let mut levels = vec![];
    for (level, parts) in found {
        let mut drawn = vec![];
        for (number, mesh) in (0i64..).zip(parts) {
            let part = Part { frame, ..Part::plain(mesh) };
            let id = catalog.placed_mesh(&part, turned);
            let paint = paints.iter().find(|(own, _)| *own == number || *own == -1);
            let name = paint.map_or(&*mesh.mesh.material, |(_, name)| &**name);
            let material = catalog.material(mesh, name, false)?;
            drawn.push((id, material));
        }
        levels.push((level, drawn));
    }
    Ok(Some(levels))
}

/// The mesh of something that stands in a scene. Nothing for what is not seen, or not there.
fn mesh_of<'a>(library: &'a Library, object: &Object) -> Option<&'a str> {
    match object.kind {
        ObjectKind::Prop => library.prop(&object.name).ok()?.mesh.as_deref(),
        ObjectKind::Item => Some(&library.item(&object.name).ok()?.mesh),
        ObjectKind::Plant => {
            let kind = library.plant(&object.name).ok()?;
            let last = kind.meshes.len().checked_sub(1)?;
            Some(&kind.meshes[(object.entry as usize).min(last)])
        }
        ObjectKind::Entry | ObjectKind::Passage | ObjectKind::Unused => None,
    }
}

impl Site<'_, '_> {
    /// Adds a mesh of the game with its levels of detail. `false` if there is no such mesh.
    fn mesh(&mut self, name: &str, place: Affine3A, casts: bool) -> Result<bool> {
        let turned = place.matrix3.determinant() < 0.0;
        let Some(levels) = levels(self.catalog, name, turned)? else { return Ok(false) };
        let thing = self.thing;
        self.out.statics.push(Static { place, levels, solid: true, casts, thing, sways: None });
        Ok(true)
    }

    fn object(&mut self, object: &Object, wanted: &Place, unknown: &mut Vec<String>) -> Result<()> {
        let Place { hour, lamps, .. } = *wanted;
        let library = self.catalog.library;
        let place = placement(object);
        match object.kind {
            ObjectKind::Prop => {
                let Some(prop) = self.catalog.found(library.prop(&object.name))? else {
                    return Ok(());
                };
                let started = match self.operations {
                    0 => Default::default(),
                    _ => prop.start(object.scale, hour),
                };
                self.operations = self.operations.saturating_sub(started.operations);
                if self.operations == 0 && started.operations > 0 {
                    let text = "start-up scripts were cut off: they run too long".into();
                    self.out.report.notes.push(text);
                }
                let name: Arc<str> = prop.name.as_str().into();
                let sources = started.particles.iter();
                let sources =
                    sources.map(|(system, at)| Source::new(name.clone(), *system, &place, *at));
                self.out.sources.extend(sources);
                if lamps > 0.0 {
                    let lit = started.lights.iter().map(|light| lamp(&place, light, lamps));
                    self.out.lights.extend(lit);
                }
                let named = started.unknown.iter().map(|code| format!("{} {code}", prop.name));
                unknown.extend(named);
                if prop.invisible() {
                    self.out.report.invisible += 1;
                } else if let Some(mesh) = &prop.mesh {
                    self.out.report.props +=
                        u32::from(self.mesh(mesh, place, prop.casts_shadow())?);
                    self.out.obstacles.push((mesh.clone(), place));
                }
            }
            ObjectKind::Item => {
                if let Some(item) = self.catalog.found(library.item(&object.name))? {
                    self.out.report.items += u32::from(self.mesh(&item.mesh, place, true)?);
                }
            }
            ObjectKind::Plant => {
                if let Some(kind) = self.catalog.found(library.plant(&object.name))?
                    && let Some(last) = kind.meshes.len().checked_sub(1)
                {
                    let mesh = &kind.meshes[(object.entry as usize).min(last)];
                    let is_there = self.mesh(mesh, place, true)?;
                    self.out.report.plants += u32::from(is_there);
                    if let Some(plant) = self.out.statics.last_mut().filter(|_| is_there) {
                        let foot = place.translation.into();
                        plant.sways = Some(Sways { foot, up: Vec3::Z, height: None });
                    }
                }
            }
            ObjectKind::Entry => self.out.entries.push(Entry {
                number: object.entry,
                position: object.position.into(),
                front: Vec3::from(object.axes[1]),
            }),
            ObjectKind::Passage | ObjectKind::Unused => {}
        }
        Ok(())
    }

    /// Level water as wide as the hills around the ground.
    fn water(
        &mut self,
        scene: &openwarband_assets::Scene,
        heights: &Heights,
        level: f32,
    ) -> Result<()> {
        let name = if scene.muddy() { MUDDY_WATER } else { WATER };
        let Some(plane) = self.catalog.found(self.catalog.library.meshes(WATER_PLANE))? else {
            return Ok(());
        };
        let material = self.catalog.material(plane[0], name, false)?;
        self.out.waves = self.catalog.moving(plane[0], name, material)?;
        let size = heights.size();
        let corner = |x: f32, y: f32| {
            let place = Vec2::new(x, y) * size;
            vertex(place.extend(level), Vec3::Z, (place / WAVES).to_array())
        };
        let vertices =
            vec![corner(-2.0, -2.0), corner(3.0, -2.0), corner(3.0, 3.0), corner(-2.0, 3.0)];
        let content = MeshContent { vertices, indices: vec![0, 1, 2, 0, 2, 3] };
        let mesh = self.catalog.made(WATER_PLANE, content);
        // Nobody stands on it.
        let levels = vec![(0, vec![(mesh, material)])];
        self.out.statics.push(Static {
            place: Affine3A::IDENTITY,
            levels,
            solid: false,
            casts: false,
            thing: None,
            sways: None,
        });
        self.out.water = Some(level);
        Ok(())
    }

    fn ground(&mut self, scene: &openwarband_assets::Scene, place: &Place) -> Result<()> {
        let file = self.catalog.found(self.catalog.library.scene_file(&scene.name))?;
        let paint = file.and_then(|file| file.paint);
        let library = self.catalog.library;
        let Some(ground) = ground::make(library, scene, paint.as_ref())? else {
            let text = format!("{} is no terrain code", scene.terrain);
            self.out.report.notes.push(text);
            return Ok(());
        };
        self.out.report.ground = format!("made from {}", ground.code);
        let heights = Heights::of(&ground);
        if let Some(level) = scene.water_level().filter(|level| heights.lowest() < *level) {
            self.water(scene, &heights, level)?;
        }
        let kinds = &library.grounds;
        let surface = Surface::new(&ground, kinds)?;
        for part in ground::build(self.catalog, &ground, &surface)? {
            self.out.statics.push(Static::plain(Affine3A::IDENTITY, vec![part]));
        }
        if let Some(name) = &scene.surroundings {
            // From 0 to 1 they are as wide as the ground, which lies in their middle.
            let size = heights.size();
            let scale = size.extend(size.max_element());
            self.mesh(name, Affine3A::from_scale(scale), true)?;
        }
        if place.grass > 0.0 {
            let grass = grass::grow(self.catalog, scene, &heights, &surface, place.grass)?;
            self.out.report.grass = grass.tufts;
            self.out.statics.extend(grass.patches);
        }
        self.out.soils = surface.soils(kinds, &heights);
        self.out.heights = Some(heights);
        Ok(())
    }
}

pub fn put_up(catalog: &mut Catalog, place: &Place) -> Result<Placed> {
    let library = catalog.library;
    let scene = &place.site(library)?;
    let out = Placed {
        site: scene.clone(),
        statics: vec![],
        lights: vec![],
        sources: vec![],
        water: None,
        waves: vec![],
        heights: None,
        soils: Soils::default(),
        entries: vec![],
        obstacles: vec![],
        report: PlaceReport {
            scene: scene.name.clone(),
            indoors: scene.indoors(),
            ..Default::default()
        },
    };
    let file = catalog.found(library.scene_file(&scene.name))?;
    let mut meshes: BTreeSet<&str> =
        scene.mesh.iter().chain(&scene.surroundings).map(|name| &**name).collect();
    for object in file.iter().flat_map(|file| &file.objects) {
        meshes.extend(mesh_of(library, object));
    }
    catalog.look_ahead(&meshes);
    let mut site = Site { catalog, out, operations: MOST_OPERATIONS, thing: None };
    if let Some(mesh) = &scene.mesh {
        site.mesh(mesh, Affine3A::IDENTITY, true)?;
        site.out.report.ground = "the room's own".into();
    }
    if scene.generated() {
        site.ground(scene, place)?;
    }
    let mut unknown = vec![];
    if let Some(file) = file {
        for (i, object) in file.objects.iter().enumerate() {
            site.thing = Some(i);
            let done = site.object(object, place, &mut unknown);
            done.with_context(|| format!("object {i} of {}", scene.name))?;
        }
    }
    unknown.sort_unstable();
    unknown.dedup();
    if !unknown.is_empty() {
        let text = format!("operations in start-up scripts not understood: {}", unknown.join(", "));
        site.out.report.notes.push(text);
    }
    site.out.report.lights = site.out.lights.len() as u32;
    site.out.report.particles = site.out.sources.len() as u32;
    Ok(site.out)
}

/// A square floor around the origin.
pub fn floor(catalog: &mut Catalog, side: f32) -> Static {
    let half = side / 2.0;
    let corners = [[-half, -half], [half, -half], [half, half], [-half, half]];
    let mesh = crate::resources::MeshContent {
        vertices: corners.map(|[x, y]| vertex(Vec3::new(x, y, 0.0), Vec3::Z, [0.0; 2])).to_vec(),
        indices: vec![0, 1, 2, 0, 2, 3],
    };
    let mesh = catalog.made("floor", mesh);
    let color = [0.22, 0.21, 0.19, 1.0];
    let material = Material { color, roughness: 0.9, ..Default::default() };
    let material = catalog.add_material("floor", material);
    Static::plain(Affine3A::IDENTITY, vec![(mesh, material)])
}
