//! The ground of scenes under the open sky.
//!
//! `openwarband-terrain` makes it from the code of the scene and what is painted in its file. Here it gets its
//! materials, and becomes meshes.

use crate::{
    resources::{Catalog, MeshContent, vertex},
    techniques,
};
use anyhow::{Context, Result, bail};
use glam::{Vec2, Vec3};
use openwarband_assets::{GroundKind, Library, Paint, Scene, SceneFile};
use openwarband_render::{
    Cover, CoverSurface, Material, MaterialId, MeshId, Technique, TextureId, TextureUse,
};
use openwarband_terrain::{self as terrain, GREEN, LAYERS, Terrain, level};
use std::collections::BTreeMap;

/// Metres on which a texture repeats as often as the table says. Pictures from above show steppe again
/// after 13.35 metres and turf after 12.15, and the table has 3.0 and 3.3 for them.
const REPEATS: f32 = 40.0;
/// The second texture of a material with two lies so many times as dense as the first, as in the shader
/// `dot3_multitex` of the original.
const SECOND: f32 = 1.237;
/// Squares along the edge of a piece of ground, which is seen or not seen as a whole.
const PIECE: usize = 24;

/// Metres from the edge of a generated ground at which the player is stopped. The running game answers this for
/// 333 grounds.
const EDGE: f32 = 24.0;

/// Makes the ground of a scene by the recipe of the library. `None` for a scene that has no generated one.
pub fn make(library: &Library, scene: &Scene, paint: Option<&Paint>) -> Result<Option<Terrain>> {
    let kinds = &library.grounds;
    let Some(code) = scene.code() else { return Ok(None) };
    let paint = paint.map(|paint| {
        let layer = |layer: &openwarband_assets::Layer<u8>| {
            let known = kinds.iter().position(|kind| kind.name == layer.name);
            let kind = known.with_context(|| format!("no kind of ground named {}", layer.name))?;
            Ok::<_, anyhow::Error>((kind as u16, layer.values.clone()))
        };
        // 0xAARRGGBB. Corners that nobody coloured are 0.
        let color = |color: &u32| match color.to_be_bytes() {
            [_, 0, 0, 0] => [255; 4],
            [alpha, red, green, blue] => [red, green, blue, alpha],
        };
        Ok::<_, anyhow::Error>(terrain::Paint {
            columns: paint.columns,
            rows: paint.rows,
            heights: paint.heights.clone().unwrap_or_default(),
            colors: paint.colors.iter().flatten().map(color).collect(),
            kinds: paint.grounds.iter().map(layer).collect::<Result<_>>()?,
        })
    });
    let ground = library.recipe.make(code, paint.transpose()?);
    check(&ground).with_context(|| scene.name.clone())?;
    Ok(Some(ground))
}

/// A step that somebody else wrote can leave corners at no height.
fn check(ground: &Terrain) -> Result<()> {
    let lost = ground.corners.iter().position(|corner| !corner.height.is_finite());
    lost.map_or(Ok(()), |n| {
        let (x, y) = (n % ground.columns, n / ground.columns);
        bail!("the corner {x}, {y} of the ground is at a height of {}", ground.corners[n].height)
    })
}

/// The heights of a scene, with what the content of its file adds to them.
pub fn heights(library: &Library, scene: &Scene, file: &[u8]) -> Result<Option<Heights>> {
    let paint = SceneFile::parse(file)?.paint;
    Ok(make(library, scene, paint.as_ref())?.as_ref().map(Heights::of))
}

/// Heights on a grid, from (0, 0) towards +X and +Y.
#[derive(Clone, Debug, PartialEq)]
pub struct Heights {
    /// Side of a square in metres.
    pub cell: f32,
    pub columns: usize,
    pub rows: usize,
    /// The lowest and the highest place that the player can go to.
    pub limits: [Vec2; 2],
    /// Along X first.
    heights: Vec<f32>,
    /// Squares that are folded from their first corner to the opposite one.
    folds: Vec<bool>,
    /// The same, unless their corners lie almost in a plane.
    bends: Vec<bool>,
}

impl Heights {
    pub fn of(ground: &Terrain) -> Self {
        // It counts from the size in the code, which the squares do not always fill.
        let size = Vec2::new(ground.code.width() as f32, ground.code.length() as f32);
        Self {
            limits: [Vec2::splat(EDGE), size - EDGE],
            cell: ground.cell,
            columns: ground.columns,
            rows: ground.rows,
            heights: ground.corners.iter().map(|corner| corner.height).collect(),
            bends: ground.squares.iter().map(|square| square.bends).collect(),
            folds: ground.squares.iter().map(|square| square.fold).collect(),
        }
    }

    pub fn flat(cell: f32, columns: usize, rows: usize, height: f32) -> Self {
        let folds = vec![false; (columns - 1) * (rows - 1)];
        let heights = vec![height; columns * rows];
        let size = Vec2::new((columns - 1) as f32, (rows - 1) as f32) * cell;
        let limits = [Vec2::splat(EDGE), size - EDGE];
        Self { cell, columns, rows, limits, heights, bends: folds.clone(), folds }
    }

    /// The same ground with every corner higher by so many metres.
    pub fn raised(&self, by: impl IntoIterator<Item = f32>) -> Self {
        let mut raised = self.clone();
        raised.heights.iter_mut().zip(by).for_each(|(height, by)| *height += by);
        for (n, bends) in raised.bends.iter().enumerate() {
            let (x, y) = (n % (self.columns - 1), n / (self.columns - 1));
            let corners = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
            let corners = corners
                .map(|(x, y)| [x as f32 * self.cell, y as f32 * self.cell, raised.corner(x, y)]);
            raised.folds[n] = *bends && !level(corners);
        }
        raised
    }

    /// Whether a place lies on it.
    pub fn has(&self, place: Vec2) -> bool {
        place.cmpge(Vec2::ZERO).all() && place.cmple(self.size()).all()
    }

    /// Metres along X and Y.
    pub fn size(&self) -> Vec2 {
        Vec2::new((self.columns - 1) as f32, (self.rows - 1) as f32) * self.cell
    }

    pub fn lowest(&self) -> f32 {
        self.heights.iter().copied().fold(f32::INFINITY, f32::min)
    }

    pub fn highest(&self) -> f32 {
        self.heights.iter().copied().fold(f32::NEG_INFINITY, f32::max)
    }

    fn corner(&self, x: usize, y: usize) -> f32 {
        self.heights[y.min(self.rows - 1) * self.columns + x.min(self.columns - 1)]
    }

    /// The two triangles of a square, folded as it is.
    pub fn square(&self, x: usize, y: usize) -> [[Vec3; 3]; 2] {
        let corner = |x: usize, y: usize| {
            Vec3::new(x as f32 * self.cell, y as f32 * self.cell, self.corner(x, y))
        };
        let (a, b) = (corner(x, y), corner(x + 1, y));
        let (c, d) = (corner(x + 1, y + 1), corner(x, y + 1));
        match self.folds[y * (self.columns - 1) + x] {
            false => [[a, b, d], [b, c, d]],
            true => [[a, b, c], [a, c, d]],
        }
    }

    /// Height at a place. Beyond the edge it is that of the edge.
    pub fn at(&self, place: Vec2) -> f32 {
        let at = (place / self.cell).max(Vec2::ZERO);
        let (x, y) = ((at.x as usize).min(self.columns - 2), (at.y as usize).min(self.rows - 2));
        let u = (at.x - x as f32).min(1.0);
        let v = (at.y - y as f32).min(1.0);
        let [a, b] = [self.corner(x, y), self.corner(x + 1, y)];
        let [c, d] = [self.corner(x, y + 1), self.corner(x + 1, y + 1)];
        match (self.folds[y * (self.columns - 1) + x], u + v < 1.0, u > v) {
            (false, true, _) => a + (b - a) * u + (c - a) * v,
            (false, false, _) => d + (c - d) * (1.0 - u) + (b - d) * (1.0 - v),
            (true, _, true) => a + (b - a) * u + (d - b) * v,
            (true, _, false) => a + (c - a) * v + (d - c) * u,
        }
    }

    /// Up from the ground, smoothed over the neighbouring squares.
    pub fn normal(&self, place: Vec2) -> Vec3 {
        let step = self.cell;
        let slope = |d: Vec2| (self.at(place + d) - self.at(place - d)) / (2.0 * step);
        Vec3::new(-slope(Vec2::new(step, 0.0)), -slope(Vec2::new(0.0, step)), 1.0).normalize()
    }
}

/// Something that lies on the ground: a kind of ground, or one of the two textures of a material that has
/// both.
#[derive(Clone, Debug, PartialEq)]
struct Coat {
    kind: usize,
    material: String,
    second: bool,
    /// It is the green ground of the region.
    green: bool,
    /// How much of it there is at every corner. It covers the coats before it.
    shares: Vec<u8>,
}

impl Coat {
    /// Metres that its texture covers, times [`REPEATS`].
    fn dense(&self, kinds: &[GroundKind]) -> f32 {
        kinds[self.kind].size * if self.second { SECOND } else { 1.0 }
    }
}

/// How the ground of a scene looks, corner by corner.
pub struct Surface {
    coats: Vec<Coat>,
    /// How many of them the generator has laid. The others are painted.
    generated: usize,
    columns: usize,
}

/// The kind of ground of each square.
#[derive(Clone, Debug, Default)]
pub struct Soils {
    columns: usize,
    cell: f32,
    /// Names of the kinds.
    pub names: Vec<String>,
    /// A position in `names`, and whether it was painted there. Along X first.
    pub squares: Vec<(u16, bool)>,
}

impl Soils {
    /// A position in `names`. `None` beside the ground, and in rooms, which have none.
    pub fn at(&self, place: Vec2) -> Option<usize> {
        let rows = self.squares.len().checked_div(self.columns)?;
        let at = place / self.cell;
        let within = at.cmpge(Vec2::ZERO).all()
            && at.cmple(Vec2::new(self.columns as f32, rows as f32)).all();
        // The last corner belongs to the last square.
        let (x, y) = ((at.x as usize).min(self.columns - 1), (at.y as usize).min(rows - 1));
        within.then(|| usize::from(self.squares[y * self.columns + x].0))
    }
}

/// From 0 to 1, the same for the same corner every time.
pub fn chance(x: i32, y: i32, seed: u32) -> f32 {
    // The finaliser of MurmurHash3 over a mix of the numbers.
    let mut h = seed ^ x.cast_unsigned().wrapping_mul(0x9e37_79b1);
    h ^= y.cast_unsigned().wrapping_mul(0x85eb_ca77).rotate_left(13);
    h = (h ^ h >> 16).wrapping_mul(0x85eb_ca6b);
    h = (h ^ h >> 13).wrapping_mul(0xc2b2_ae35);
    ((h ^ h >> 16) >> 8) as f32 / (1 << 24) as f32
}

/// Chances at points a length apart, with smooth values between them.
pub fn waves(place: Vec2, length: f32, seed: u32) -> f32 {
    let at = place / length;
    let low = at.floor();
    let t = at - low;
    let t = t * t * (Vec2::splat(3.0) - t * 2.0);
    let corner = |dx, dy| chance(low.x as i32 + dx, low.y as i32 + dy, seed);
    let along = |dy| corner(0, dy) + (corner(1, dy) - corner(0, dy)) * t.x;
    along(0) + (along(1) - along(0)) * t.y
}

impl Surface {
    pub fn new(ground: &Terrain, kinds: &[GroundKind]) -> Result<Self> {
        let corners = ground.corners.len();
        let mut coats: Vec<Coat> = vec![];
        let known = |kind: u16| {
            let known = kinds.get(usize::from(kind)).map(|_| usize::from(kind));
            known.with_context(|| format!("the table has no kind of ground {kind}"))
        };
        // Where grass grows, earth and grass are two textures of one material.
        let both = ground.both.map(known).transpose()?;
        let both = both.and_then(|both| Some((both, kinds[both].under.clone()?)));
        for layer in 0..LAYERS {
            let shares = ground.corners.iter().map(|corner| corner.shares[layer]);
            let shares: Vec<u8> =
                shares.map(|share| (share.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
            let Some(kind) = ground.layers[layer].map(known).transpose()? else { continue };
            if shares.iter().all(|share| *share == 0) {
                continue;
            }
            let (kind, material) = match &both {
                Some((kind, both)) if layer == terrain::EARTH || layer == GREEN => {
                    (*kind, both.clone())
                }
                _ => (kind, kinds[kind].material.clone()),
            };
            let second = both.is_some() && layer == GREEN;
            coats.push(Coat { kind, material, second, green: layer == GREEN, shares });
        }
        let generated = coats.len();
        for (kind, values) in ground.paint.iter().flat_map(|paint| &paint.kinds) {
            let paint = ground.paint.as_ref().map_or(0, |paint| paint.columns);
            // Corner on corner from the first one, as everything that is painted.
            let mut shares = vec![0; corners];
            for (n, share) in shares.iter_mut().enumerate() {
                let (x, y) = (n % ground.columns, n / ground.columns);
                *share =
                    (x < paint).then(|| values.get(y * paint + x)).flatten().copied().unwrap_or(0);
            }
            let kind = known(*kind)?;
            let material = kinds[kind].material.clone();
            let green = ground.layers[GREEN].is_some_and(|green| usize::from(green) == kind);
            coats.push(Coat { kind, material, second: false, green, shares });
        }
        Ok(Self { coats, generated, columns: ground.columns })
    }

    /// How much is seen of each coat at a corner, from the last one down.
    fn seen(&self, x: usize, y: usize) -> impl Iterator<Item = (usize, f32)> {
        let mut left = 1.0;
        self.coats.iter().enumerate().rev().map(move |(n, coat)| {
            let share = coat.shares.get(y * self.columns + x).copied().unwrap_or(0);
            let seen = left * f32::from(share) / 255.0;
            left -= seen;
            (n, seen)
        })
    }

    /// What covers most of each square: the last kind that was painted over more than half of it, or else the
    /// kind that is seen most.
    pub fn soils(&self, kinds: &[GroundKind], heights: &Heights) -> Soils {
        let (columns, rows) = (heights.columns - 1, heights.rows - 1);
        let square = |x: usize, y: usize| {
            let corners = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)];
            let covers = |coat: &&Coat| {
                let sum = |(x, y): (usize, usize)| u32::from(coat.shares[y * self.columns + x]);
                corners.map(sum).iter().sum::<u32>() > 510
            };
            if let Some(painted) = self.coats[self.generated..].iter().rev().find(covers) {
                return (painted.kind as u16, true);
            }
            let mut shares = vec![0.0; self.coats.len()];
            for (x, y) in corners {
                self.seen(x, y).for_each(|(n, seen)| shares[n] += seen);
            }
            let most = (0..shares.len()).max_by(|a, b| shares[*a].total_cmp(&shares[*b]));
            let coat = most.map(|most| &self.coats[most]);
            // Below grass, the first texture is that of the earth.
            let kind = coat.map_or(0, |coat| match &kinds[coat.kind].under {
                Some(both) if *both == coat.material && !coat.second => bare(kinds, both),
                _ => coat.kind,
            });
            (kind as u16, false)
        };
        let places = (0..rows).flat_map(|y| (0..columns).map(move |x| (x, y)));
        Soils {
            columns,
            cell: heights.cell,
            names: kinds.iter().map(|kind| kind.name.clone()).collect(),
            squares: places.map(|(x, y)| square(x, y)).collect(),
        }
    }

    /// How much of a corner is covered by the green ground of the region, which plants need.
    pub fn green(&self, x: usize, y: usize) -> f32 {
        self.seen(x, y).filter(|(n, _)| self.coats[*n].green).map(|(_, seen)| seen).sum()
    }
}

/// The kind of ground below the grass of a material such as `ground_forest_under_grass`.
fn bare(kinds: &[GroundKind], both: &str) -> usize {
    let below = |kind: &GroundKind| both.starts_with(&kind.material);
    kinds.iter().position(below).unwrap_or_default()
}

/// Colour and normal map of a coat.
fn textures(catalog: &mut Catalog, coat: &Coat) -> Result<(Option<TextureId>, Option<TextureId>)> {
    let library = catalog.library;
    let found = library.materials().find(|m| m.name.eq_ignore_ascii_case(&coat.material));
    let Some(found) = found else {
        *catalog.missing.entry(format!("material {}", coat.material)).or_default() += 1;
        return Ok((None, None));
    };
    let color = if coat.second { &found.second } else { &found.diffuse };
    let color = color.as_ref().map(|name| catalog.texture(name, TextureUse::Data));
    let normal = found.normal.as_ref().map(|name| catalog.normal_map(name));
    Ok((color.transpose()?.flatten(), normal.transpose()?.flatten()))
}

/// Meshes of the ground with their materials.
///
/// A material has room for three coats over the lowest. Squares go to the material that has the coats they
/// need. Where there are more, those that are seen least are left out.
pub fn build(
    catalog: &mut Catalog,
    ground: &Terrain,
    surface: &Surface,
) -> Result<Vec<(MeshId, MaterialId)>> {
    let kinds = &catalog.library.grounds;
    let (columns, rows) = (ground.columns, ground.rows);
    let mut sets: BTreeMap<Vec<usize>, Vec<[usize; 2]>> = BTreeMap::new();
    for y in 0..rows - 1 {
        for x in 0..columns - 1 {
            let mut there = vec![0.0; surface.coats.len()];
            for (x, y) in [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)] {
                surface.seen(x, y).for_each(|(n, seen)| there[n] += seen);
            }
            let mut there: Vec<(usize, f32)> =
                there.into_iter().enumerate().filter(|&(_, seen)| seen > 0.02).collect();
            there.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            let mut set: Vec<_> = there.into_iter().take(4).map(|(n, _)| n).collect();
            set.sort_unstable();
            sets.entry(set).or_default().push([x, y]);
        }
    }
    // Squares whose coats are part of a larger set join it, if the lowest one is the same. Fewer materials
    // are fewer draws.
    let larger = |set: &Vec<usize>, sets: &BTreeMap<Vec<usize>, Vec<[usize; 2]>>| {
        let holds = |other: &&Vec<usize>| {
            other.len() > set.len()
                && other.first() == set.first()
                && set.iter().all(|coat| other.contains(coat))
        };
        sets.keys().filter(holds).max_by_key(|other| (other.len(), sets[*other].len())).cloned()
    };
    let mut order: Vec<_> = sets.keys().cloned().collect();
    order.sort_by_key(Vec::len);
    for set in order {
        if let Some(home) = larger(&set, &sets)
            && let Some(squares) = sets.remove(&set)
        {
            sets.entry(home).or_default().extend(squares);
        }
    }

    let rule = techniques::known(techniques::GROUND).unwrap_or_else(techniques::usual);
    let id = catalog.rule(rule);
    let technique =
        Technique { id, second: None, around: None, gloss: [0.0; 3], power: 1.0, after: false };
    let mut out = vec![];
    for (set, squares) in sets {
        let Some((lowest, set)) = set.split_first() else { continue };
        let lowest = &surface.coats[*lowest];
        let base = textures(catalog, lowest)?;
        let size = REPEATS / lowest.dense(kinds);
        let cover = if set.is_empty() {
            None
        } else {
            let mut mask = vec![255; columns * rows * 4];
            for (corner, pixel) in mask.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let share = |n: &usize| surface.coats[*n].shares.get(corner).copied().unwrap_or(0);
                let mut shares = set.iter().map(share);
                pixel[..3].fill_with(|| shares.next().unwrap_or(0));
            }
            let mut surfaces = [None; 3];
            for (slot, &n) in surfaces.iter_mut().zip(set) {
                let coat = &surface.coats[n];
                let (base_color, normal) = textures(catalog, coat)?;
                *slot = base_color.map(|base_color| CoverSurface {
                    base_color,
                    normal,
                    color: [1.0; 3],
                    repeat: coat.dense(kinds) / lowest.dense(kinds),
                });
            }
            // Corners of the ground are the middles of the mask's pixels.
            let to_mask = |corners: usize| size / ground.cell / corners as f32;
            Some(Cover {
                mask: catalog.pixels([columns as u32, rows as u32], mask, TextureUse::Data),
                mask_scale: [to_mask(columns), -to_mask(rows)],
                mask_offset: [0.5 / columns as f32, 0.5 / rows as f32],
                surfaces,
            })
        };
        let material = Material {
            base_color: base.0,
            normal: base.1,
            cover,
            technique: Some(technique),
            ..Default::default()
        };
        let material = catalog.add_material("", material);
        let mut pieces: BTreeMap<[usize; 2], Vec<[usize; 2]>> = BTreeMap::new();
        for [x, y] in squares {
            pieces.entry([x / PIECE, y / PIECE]).or_default().push([x, y]);
        }
        for squares in pieces.into_values() {
            let mesh = piece(ground, size, &squares);
            out.push((catalog.made("ground", mesh), material));
        }
    }
    Ok(out)
}

fn piece(ground: &Terrain, size: f32, squares: &[[usize; 2]]) -> MeshContent {
    let mut content = MeshContent::default();
    let mut known = BTreeMap::new();
    for &[x, y] in squares {
        let [a, b, c, d] = [[x, y], [x + 1, y], [x, y + 1], [x + 1, y + 1]].map(|[x, y]| {
            *known.entry([x, y]).or_insert_with(|| {
                let there = ground.corner(x, y);
                let place = Vec3::from(ground.place(x, y));
                let normal = Vec3::from(there.normal);
                // The top of a texture lies towards +Y.
                let uv = place.truncate() / size * Vec2::new(1.0, -1.0);
                let mut corner = vertex(place, normal, uv.into());
                let along = (Vec3::X - normal * normal.x).normalize();
                corner.tangent = along.extend(-1.0).into();
                let [red, green, blue, _] = there.color;
                corner.color = [red, green, blue, 255];
                content.vertices.push(corner);
                content.vertices.len() as u32 - 1
            })
        });
        content.indices.extend(match ground.squares[y * (ground.columns - 1) + x].fold {
            false => [a, b, c, b, d, c],
            true => [a, b, d, a, d, c],
        });
    }
    content
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One square of a metre whose far corner is a metre high.
    fn square(fold: bool) -> Heights {
        let level = Heights::flat(1.0, 2, 2, 0.0);
        Heights { heights: vec![0.0, 0.0, 0.0, 1.0], folds: vec![fold], bends: vec![fold], ..level }
    }

    #[test]
    fn heights_follow_the_fold_of_a_square() {
        let middle = Vec2::splat(0.5);
        // Folded between the two low corners, or from the low corner to the high one.
        assert_eq!(square(false).at(middle), 0.0);
        assert_eq!(square(true).at(middle), 0.5);
    }

    #[test]
    fn a_square_that_gets_level_loses_its_fold() {
        let level = square(true).raised([0.0, 0.0, 0.0, -1.0]);
        assert_eq!(level, Heights { bends: vec![true], ..Heights::flat(1.0, 2, 2, 0.0) });
        // It folds again when the corner is raised again.
        assert_eq!(level.raised([0.0, 0.0, 0.0, 1.0]), square(true));
    }

    fn kinds() -> Vec<GroundKind> {
        let kind = |name: &str, material: &str, under: Option<&str>| GroundKind {
            name: name.into(),
            material: material.into(),
            under: under.map(str::to_owned),
            size: 4.0,
            color: None,
        };
        vec![
            kind("rock", "rock", None),
            kind("turf", "grass", Some("bare_under_grass")),
            kind("earth", "bare", None),
            kind("path", "gravel", None),
        ]
    }

    #[test]
    fn the_last_kind_that_covers_most_of_a_square_is_there() {
        let mut ground = Terrain::level("0x0".parse().unwrap());
        ground.layers[..3].copy_from_slice(&[Some(0), Some(2), Some(1)]);
        // Grass at the first two corners of a row, then earth, and a path at the fifth and sixth.
        for (n, corner) in ground.corners.iter_mut().enumerate() {
            corner.shares[1] = 1.0;
            corner.shares[2] = if n % 41 < 2 { 1.0 } else { 0.2 };
        }
        let path = [0, 0, 0, 0, 255, 255].repeat(2);
        ground.paint = Some(terrain::Paint {
            columns: 6,
            rows: 2,
            kinds: vec![(3, path)],
            ..Default::default()
        });
        let kinds = kinds();
        let surface = Surface::new(&ground, &kinds).unwrap();
        let soils = surface.soils(&kinds, &Heights::of(&ground));
        let at = |x: f32| soils.at(Vec2::new(x, 1.0)).map(|kind| soils.names[kind].as_str());
        assert_eq!(
            [at(1.0), at(5.0), at(9.0), at(13.0)],
            [Some("turf"), Some("earth"), Some("path"), Some("earth")]
        );
        assert_eq!([at(-0.1), at(80.1)], [None, None]);
        assert!(!soils.squares[2].1 && soils.squares[4].1);
        let green = [0, 2, 4].map(|x| (surface.green(x, 0) * 100.0).round());
        assert_eq!(green, [100.0, 20.0, 0.0]);
    }

    #[test]
    fn a_ground_with_a_corner_at_no_height_is_an_error_that_names_it() {
        let mut ground = Terrain::level("0x0".parse().unwrap());
        assert!(check(&ground).is_ok());
        for lost in [f32::NAN, f32::INFINITY] {
            ground.corners[ground.columns * 2 + 3].height = lost;
            let told = check(&ground).unwrap_err().to_string();
            assert_eq!(told, format!("the corner 3, 2 of the ground is at a height of {lost}"));
        }
    }

    #[test]
    fn corners_have_their_own_height() {
        let ground = square(false);
        assert_eq!([ground.at(Vec2::ZERO), ground.at(Vec2::ONE)], [0.0, 1.0]);
    }

    #[test]
    fn the_edge_goes_on_beyond_the_ground() {
        assert_eq!(square(true).at(Vec2::splat(9.0)), 1.0);
    }
}
