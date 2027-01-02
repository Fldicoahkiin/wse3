//! Grass and small plants that grow by themselves.
//!
//! Scene files hold every tree and bush. Kinds of plants that the table calls grass are in none of them: the
//! game sows them on the green ground of the region. How many there are, on how much green ground they begin, and
//! how they stand together was read from 2,600 plants of three scenes in the running original. Its random numbers
//! are not known, so each plant stands elsewhere.

use crate::{
    air::Sways,
    ground::{Heights, Surface, chance, waves},
    place::Static,
    resources::{Catalog, MeshContent, MeshSource},
};
use anyhow::Result;
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};
use openwarband_assets::{Climate, PlantKind, Scene};
use openwarband_render::{Material, MaterialId, Vertex};

/// Metres along the edge of a patch, whose tufts are one mesh.
const PATCH: f32 = 12.0;
/// How high a patch counts as at least when wind moves it, in metres.
const LOWEST: f32 = 0.5;
/// Metres between places where a tuft may stand.
const STEP: f32 = 0.6;
/// Plants on a square metre of green ground for each unit of the density in the table: of kinds that the table
/// guarantees, and of others.
const PLENTY: [f32; 2] = [0.0001, 0.00024];
/// Share of the pattern of each kind that stays bare. Those that are guaranteed stand more evenly.
const BARE: [f32; 2] = [0.25, 0.5];
/// What makes the mean of both patterns 1.
const EVEN: [f32; 2] = [2.9, 5.6];
/// Metres within which plants of a kind stand together.
const STAND: f32 = 12.0;
/// The share of green ground at which the first plants grow, and that at which there are as many as can be.
const GREEN: [f32; 2] = [0.25, 0.7];
/// Kinds that grow in a scene besides those that the table guarantees.
const OTHERS: usize = 3;
/// Degrees beyond which nothing holds on.
const STEEPEST: f32 = 50.0;

pub struct Grass {
    pub patches: Vec<Static>,
    pub tufts: u32,
}

/// A mesh of a kind, ready to be copied.
struct Tuft {
    parts: Vec<(MeshContent, MaterialId)>,
}

struct Sort<'a> {
    kind: &'a PlantKind,
    tufts: Vec<Tuft>,
    /// Sets the pattern apart from that of other kinds.
    seed: u32,
}

/// Kinds that grow in a scene: those that the table guarantees, and some others by the code of the terrain.
fn chosen<'a>(plants: &'a [PlantKind], scene: &Scene) -> Vec<&'a PlantKind> {
    let (climate, forest) = scene.region().unwrap_or((Climate::Plain, false));
    let grows =
        |kind: &&PlantKind| kind.is_grass() && kind.grows_in(climate, forest) && kind.density() > 0;
    // The plants of a variant take the place of all others, if it has any.
    let wanted = scene.code().map_or(0, |code| code.variant());
    let has_own = plants.iter().filter(grows).any(|kind| kind.variant() == wanted);
    let variant = if has_own { wanted } else { 0 };
    let (mut always, mut others): (Vec<_>, Vec<_>) = (plants.iter().filter(grows))
        .filter(|kind| kind.variant() == variant)
        .partition(|kind| kind.is_guaranteed());
    let seed = scene.code().map_or(0, |code| code.plant_seed());
    for n in 0..OTHERS.min(others.len()) {
        let pick = chance(n as i32, 0, seed) * others.len() as f32;
        always.push(others.swap_remove(pick as usize));
    }
    always
}

fn sorts<'a>(catalog: &mut Catalog<'a>, scene: &Scene) -> Result<Vec<Sort<'a>>> {
    let library = catalog.library;
    let mut sorts = vec![];
    for (seed, kind) in (100..).zip(chosen(&library.plants, scene)) {
        let mut tufts = vec![];
        for name in &kind.meshes {
            let Some(meshes) = catalog.found(library.meshes(name))? else { continue };
            let mut parts = vec![];
            for mesh in meshes {
                let source = MeshSource::Game {
                    mesh,
                    frame: None,
                    shape: None,
                    mirror: false,
                    even: true,
                    turned: false,
                    fresh: None,
                };
                let material = catalog.material(mesh, &mesh.mesh.material, false)?;
                // The shadow of a blade of grass is thinner than what a shadow map can hold.
                let (name, plain) = catalog.materials[material.0 as usize].clone();
                let blades = Material {
                    receives_shadow: true,
                    casts_shadow: false,
                    two_sided: true,
                    ..plain
                };
                let known = catalog.materials.iter().position(|(_, other)| *other == blades);
                let material = match known {
                    Some(i) => MaterialId(i as u32),
                    None => catalog.add_material(&name, blades),
                };
                parts.push((source.content()?, material));
            }
            tufts.push(Tuft { parts });
        }
        if !tufts.is_empty() {
            sorts.push(Sort { kind, tufts, seed });
        }
    }
    Ok(sorts)
}

/// Sows a scene. `amount` is 1 for as much as in the game.
pub fn grow(
    catalog: &mut Catalog,
    scene: &Scene,
    heights: &Heights,
    surface: &Surface,
    amount: f32,
) -> Result<Grass> {
    let mut grass = Grass { patches: vec![], tufts: 0 };
    if scene.code().is_some_and(|code| code.bare() != 0) {
        return Ok(grass);
    }
    let sorts = sorts(catalog, scene)?;
    let size = heights.size();
    let patches = (size / PATCH).ceil();
    let across = (PATCH / STEP) as i32;
    for patch_y in 0..patches.y as i32 {
        for patch_x in 0..patches.x as i32 {
            let mut drawn: Vec<(MaterialId, MeshContent)> = vec![];
            for i in 0..across * across {
                let (x, y) = (patch_x * across + i % across, patch_y * across + i / across);
                let shift = Vec2::new(chance(x, y, 11), chance(x, y, 12));
                let place = (Vec2::new(x as f32, y as f32) + shift) * STEP;
                if place.x >= size.x || place.y >= size.y {
                    continue;
                }
                let green = green(surface, place / heights.cell);
                let mut pick = chance(x, y, 13);
                for sort in &sorts {
                    let which = usize::from(!sort.kind.is_guaranteed());
                    let wave = waves(place, STAND, sort.seed) - BARE[which];
                    let stand = (wave / (1.0 - BARE[which])).max(0.0) * EVEN[which];
                    let plenty = PLENTY[which] * sort.kind.density() as f32 * STEP * STEP * amount;
                    pick -= plenty
                        * stand
                        * ((green - GREEN[0]) / (GREEN[1] - GREEN[0])).clamp(0.0, 1.0);
                    if pick < 0.0 {
                        let normal = heights.normal(place);
                        if normal.z < STEEPEST.to_radians().cos() {
                            break;
                        }
                        let foot = place.extend(heights.at(place));
                        tuft(&mut drawn, sort, foot, normal, [x, y]);
                        grass.tufts += 1;
                        break;
                    }
                }
            }
            if drawn.is_empty() {
                continue;
            }
            // All of a patch sways above the slope that it stands on.
            let middle = (Vec2::new(patch_x as f32, patch_y as f32) + 0.5) * PATCH;
            let middle = middle.min(size);
            let (foot, up) = (middle.extend(heights.at(middle)), slope(heights, middle));
            for (material, content) in drawn {
                let above = |vertex: &Vertex| up.dot(Vec3::from(vertex.position) - foot);
                let highest = content.vertices.iter().map(above).fold(0.0, f32::max);
                let sways = Some(Sways { foot, up, height: Some(highest.max(LOWEST)) });
                let mesh = catalog.made("grass", content);
                let patch = Static::plain(Affine3A::IDENTITY, vec![(mesh, material)]);
                grass.patches.push(Static { solid: false, casts: false, sways, ..patch });
            }
        }
    }
    Ok(grass)
}

/// Which way the ground of a patch around this place faces.
fn slope(heights: &Heights, middle: Vec2) -> Vec3 {
    let rise = |way: Vec2| {
        let ends = [1.0, -1.0].map(|side| heights.at(middle + way * side * PATCH / 2.0));
        (ends[0] - ends[1]) / PATCH
    };
    Vec3::new(-rise(Vec2::X), -rise(Vec2::Y), 1.0).normalize()
}

/// The share of green ground at a place, counted in squares.
fn green(surface: &Surface, place: Vec2) -> f32 {
    let low = place.floor();
    let t = place - low;
    let corner = |dx: f32, dy: f32| surface.green((low.x + dx) as usize, (low.y + dy) as usize);
    let along = |dy: f32| corner(0.0, dy) + (corner(1.0, dy) - corner(0.0, dy)) * t.x;
    along(0.0) + (along(1.0) - along(0.0)) * t.y
}

fn tuft(
    drawn: &mut Vec<(MaterialId, MeshContent)>,
    sort: &Sort,
    foot: Vec3,
    normal: Vec3,
    [x, y]: [i32; 2],
) {
    let which = (chance(x, y, 14) * sort.tufts.len() as f32) as usize;
    let turn = Quat::from_rotation_z(chance(x, y, 15) * std::f32::consts::TAU);
    let lean = if sort.kind.follows_ground() {
        Quat::from_rotation_arc(Vec3::Z, normal)
    } else {
        Quat::IDENTITY
    };
    let scale = 0.7 + 0.5 * chance(x, y, 16);
    let place = Mat3::from_quat(lean * turn) * scale;
    for (part, material) in &sort.tufts[which.min(sort.tufts.len() - 1)].parts {
        let index = drawn.iter().position(|(m, _)| m == material).unwrap_or_else(|| {
            drawn.push((*material, MeshContent::default()));
            drawn.len() - 1
        });
        let content = &mut drawn[index].1;
        let first = content.vertices.len() as u32;
        content.vertices.extend(part.vertices.iter().map(|vertex| {
            let position = place * Vec3::from(vertex.position) + foot;
            // As bright as the ground that it grows on.
            openwarband_render::Vertex {
                position: position.into(),
                normal: normal.into(),
                ..*vertex
            }
        }));
        content.indices.extend(part.indices.iter().map(|i| i + first));
    }
}
