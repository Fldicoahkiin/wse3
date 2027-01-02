//! Draws tableaus: small scenes that scripts put together, as pictures for screens and for things in the game.
//!
//! What is flat is drawn as pieces of a sheet, and people as a scene of their own. The layers come together here,
//! since others look through a tableau where it has nothing.

use crate::{
    icon::{self, Shown},
    resources::Pace,
    scene::{Effects, LightSource, Person, Prop, Scene, ToneCurve, View},
    shelf::{GameShelf, Pictures},
    stage::{Content, Stage},
};
use anyhow::{Context, Result};
use glam::{Mat3, Vec3};
use openwarband_assets::Library;
use openwarband_render::{
    Frame, Over, Piece, PixelFormat, Renderer, Run, SheetKind, TargetDesc, TargetFormat, TargetId,
    TextureId, TextureSource, TextureUse,
};
use openwarband_screens::{
    Action, Blending, Lens, Painted, Painting, Paintings, ShapeCorner, Shelf, Stand, Worn,
};
use std::{collections::HashMap, f32::consts::PI, time::Duration};

/// Tableaus on tableaus.
const MOST_DEPTH: usize = 8;
/// The edge of a picture has at most so many points.
const MOST_EDGE: u32 = 1024;
/// Pictures of a scene until its edges are smooth.
const PICTURES: u32 = 8;

/// A picture that can be looked through, from the upper left corner: red, green, blue and alpha from 0 to 1.
#[derive(Clone, Debug)]
pub(crate) struct Layer {
    pub size: [u32; 2],
    pub points: Vec<[f32; 4]>,
}

impl Layer {
    pub fn filled(size: [u32; 2], point: [f32; 4]) -> Self {
        Self { size, points: vec![point; (size[0] * size[1]) as usize] }
    }

    /// From what the renderer has drawn over nothing. There, colours count by how much of a point is covered.
    fn read(size: [u32; 2], bytes: &[u8]) -> Self {
        let point = |point: &[u8; 4]| {
            let [r, g, b, a] = point.map(|n| f32::from(n) / 255.0);
            if a > 0.0 { [r / a, g / a, b / a, a].map(|n| n.min(1.0)) } else { [0.0; 4] }
        };
        Self { size, points: bytes.as_chunks().0.iter().map(point).collect() }
    }

    /// Lays another one of the same size over it.
    fn cover(&mut self, above: &Self) {
        for (under, over) in self.points.iter_mut().zip(&above.points) {
            let rest = under[3] * (1.0 - over[3]);
            let alpha = over[3] + rest;
            if alpha > 0.0 {
                (0..3).for_each(|n| under[n] = (over[n] * over[3] + under[n] * rest) / alpha);
            }
            under[3] = alpha;
        }
    }

    /// Lets through as much as another one has, in each colour and in alpha.
    fn shade(&mut self, by: &Self) {
        for (under, over) in self.points.iter_mut().zip(&by.points) {
            (0..4).for_each(|n| under[n] *= over[n]);
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.points.iter().flat_map(|p| p.map(|n| (n * 255.0).round() as u8)).collect()
    }

    /// The same half as large. Colours count by how much is there of them.
    pub fn half(&self) -> Self {
        let size = self.size.map(|edge| (edge / 2).max(1));
        let point = |n: u32| {
            let (x, y) = (n % size[0] * 2, n / size[0] * 2);
            let mut sum = [0.0f32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let at = [(x + dx).min(self.size[0] - 1), (y + dy).min(self.size[1] - 1)];
                let [r, g, b, a] = self.points[(at[1] * self.size[0] + at[0]) as usize];
                sum = [sum[0] + r * a, sum[1] + g * a, sum[2] + b * a, sum[3] + a];
            }
            let [r, g, b, a] = sum;
            if a > 0.0 { [r / a, g / a, b / a, a / 4.0] } else { [0.0; 4] }
        };
        Self { size, points: (0..size[0] * size[1]).map(point).collect() }
    }
}

/// A corner on its way to a sheet: where it is, where in the picture, and its colour.
type Corner = (Vec3, [f32; 2], [u8; 4]);

/// Something flat with one picture.
struct Flat {
    pieces: Vec<Piece>,
    picture: Option<TextureId>,
    blending: Blending,
}

/// What a camera sees of a place: where in the picture, in shares from the upper left corner, and how far away.
fn seen(lens: &Lens, place: Vec3) -> ([f32; 2], f32) {
    let [right, up, back] = lens.stand.axes.map(Vec3::from);
    let from = place - Vec3::from(lens.stand.at);
    let (x, y, far) = (from.dot(right), from.dot(up), -from.dot(back));
    let nearer = if lens.perspective { lens.near / far.max(1e-3) } else { 1.0 };
    let [wide, high] = lens.sees.map(|length| length.max(1e-6));
    ([0.5 + x * nearer / wide, 0.5 - y * nearer / high], far)
}

fn stood(stand: &Stand, scale: [f32; 3], place: [f32; 3]) -> Vec3 {
    let place = Vec3::from(place) * Vec3::from(scale);
    Vec3::from(stand.at) + Mat3::from_cols_array_2d(&stand.axes) * place
}

/// The way that a front points to, in degrees from +Y to the left.
fn heading(stand: &Stand) -> f32 {
    let [x, y, _] = stand.axes[1];
    (-x).atan2(y).to_degrees()
}

/// The size to draw a tableau in: as high as it says, and as wide as its camera sees.
fn fitting(painting: &Painting) -> [u32; 2] {
    let [width, height] = painting.size.map(|edge| edge.clamp(1, MOST_EDGE));
    let [wide, high] = painting.lens.sees;
    let shape = wide / high;
    if painting.lens.perspective && shape.is_finite() && shape > 0.0 {
        [(height as f32 * shape).round().clamp(1.0, MOST_EDGE as f32) as u32, height]
    } else {
        [width, height]
    }
}

/// Draws tableaus from what scripts have put on them.
pub struct Studio<'s, 'l> {
    pub library: &'l Library,
    pub shelf: &'s GameShelf,
    pub paintings: &'s Paintings,
}

/// A picture in the making.
struct Work<'w> {
    renderer: &'w mut Renderer,
    pictures: &'w mut Pictures,
    /// Scenes that have been drawn. A tableau and its mask often show the same people.
    scenes: HashMap<String, Layer>,
    /// What flat things are drawn into, by its size.
    targets: HashMap<[u32; 2], TargetId>,
}

impl<'w> Work<'w> {
    fn new(renderer: &'w mut Renderer, pictures: &'w mut Pictures) -> Self {
        Self { renderer, pictures, scenes: HashMap::new(), targets: HashMap::new() }
    }

    fn end(self) -> Result<()> {
        let Self { renderer, targets, .. } = self;
        Ok(targets.into_values().try_for_each(|target| renderer.destroy_target(target))?)
    }

    /// Puts something flat over the others that are to be laid over a layer. What only lets light through goes by
    /// itself.
    fn add(&mut self, layer: &mut Layer, flats: &mut Vec<Flat>, flat: Flat) -> Result<()> {
        let is_shade = |flat: &Flat| flat.blending == Blending::Shade;
        if is_shade(&flat) || flats.last().is_some_and(is_shade) {
            self.lay(layer, flats)?;
        }
        flats.push(flat);
        Ok(())
    }

    /// Lays flat things over a layer, those behind first. The card draws them all at once, because looking at what
    /// it has drawn takes much longer than drawing.
    fn lay(&mut self, layer: &mut Layer, flats: &mut Vec<Flat>) -> Result<()> {
        let Some(blending) = flats.first().map(|flat| flat.blending) else { return Ok(()) };
        let target = match self.targets.get(&layer.size) {
            Some(target) => *target,
            None => {
                let target = target(self.renderer, layer.size)?;
                self.targets.insert(layer.size, target);
                target
            }
        };
        let run = |flat: &Flat| Run {
            kind: match flat.blending {
                Blending::Solid => SheetKind::Solid,
                _ => SheetKind::Picture,
            },
            picture: flat.picture,
            count: flat.pieces.len() as u32,
        };
        let runs: Vec<_> = flats.iter().map(run).collect();
        let pieces: Vec<_> = flats.drain(..).flat_map(|flat| flat.pieces).collect();
        let own = self.renderer.create_sheet();
        self.renderer.update_sheet(own, &pieces, &runs)?;
        let frame = Frame { background: [0.0; 4], ..Frame::new(Scene::default().camera()) };
        let over = Over { sheets: &[own], ..Over::default() };
        let drawn = self.renderer.render_over(target, &frame, over);
        let bytes = drawn.and_then(|_| self.renderer.read(target));
        self.renderer.destroy_sheet(own)?;
        let drawn = Layer::read(layer.size, &bytes.context("a tableau")?);
        match blending {
            Blending::Shade => layer.shade(&drawn),
            _ => layer.cover(&drawn),
        }
        Ok(())
    }
}

impl Studio<'_, '_> {
    /// Draws a tableau with its value, and gives it as a texture. None if nobody has painted it.
    pub fn texture(
        &self,
        renderer: &mut Renderer,
        pictures: &mut Pictures,
        key: (i64, i64),
    ) -> Result<Option<TextureId>> {
        let mut work = Work::new(renderer, pictures);
        let layer = self.layer(&mut work, key, 0);
        work.end()?;
        layer?.map(|layer| upload(renderer, &layer)).transpose()
    }

    /// The same as points: red, green, blue and alpha from the upper left corner, with the width and the height.
    pub fn pixels(
        &self,
        renderer: &mut Renderer,
        pictures: &mut Pictures,
        key: (i64, i64),
    ) -> Result<Option<([u32; 2], Vec<u8>)>> {
        let mut work = Work::new(renderer, pictures);
        let layer = self.layer(&mut work, key, 0);
        work.end()?;
        Ok(layer?.map(|layer| (layer.size, layer.bytes())))
    }

    fn blending(&self, material: &str) -> Blending {
        // One that nobody has asked for before is looked up first.
        self.shelf.material(material);
        self.shelf.supply(self.library);
        self.shelf.material(material).0
    }

    fn layer(&self, work: &mut Work, key: (i64, i64), depth: usize) -> Result<Option<Layer>> {
        let Some(painting) = self.paintings.get(&key).filter(|_| depth < MOST_DEPTH) else {
            return Ok(None);
        };
        let (lens, size) = (&painting.lens, fitting(painting));
        // Those behind come first. What stands at the same distance stays in the order of the script.
        let mut things: Vec<_> = painting.things.iter().collect();
        let far = |thing: &Painted| seen(lens, thing.stand().at.into()).1;
        things.sort_by(|a, b| far(b).total_cmp(&far(a)));

        let mut layer = Layer::filled(size, painting.background);
        let mut people = false;
        let mut flats = vec![];
        for thing in things {
            match thing {
                Painted::Mesh { mesh, stand, scale, alpha, color } => {
                    let color = color.unwrap_or([255; 3]);
                    for shape in self.shelf.mesh(*mesh).iter() {
                        let corner = |corner: &ShapeCorner| {
                            let [r, g, b, a] = corner.color;
                            let part = |own: u8, n: usize| {
                                (u16::from(own) * u16::from(color[n]) / 255) as u8
                            };
                            let a = (f32::from(a) * alpha.clamp(0.0, 1.0)) as u8;
                            let color = [part(r, 0), part(g, 1), part(b, 2), a];
                            (stood(stand, *scale, corner.place), corner.uv, color)
                        };
                        let corners: Vec<Corner> = shape.corners.iter().map(corner).collect();
                        let picture = work.pictures.ready(work.renderer, self.shelf, shape.picture);
                        let (pieces, blending) = (pieces(lens, size, &corners), shape.blending);
                        work.add(&mut layer, &mut flats, Flat { pieces, picture, blending })?;
                    }
                }
                Painted::Tableau { tableau, value, stand } => {
                    let key = (*tableau, *value);
                    let Some(other) = self.layer(work, key, depth + 1)? else { continue };
                    let own = &self.paintings[&key];
                    let [low, high] = own.corners.map(|corner| corner.map(|n| n / 1000.0));
                    let corner = |x: f32, y: f32, uv| -> Corner {
                        (stood(stand, [1.0; 3], [x, y, 0.0]), uv, [255; 4])
                    };
                    let a = corner(low[0], low[1], [0.0, 1.0]);
                    let b = corner(high[0], low[1], [1.0, 1.0]);
                    let c = corner(high[0], high[1], [1.0, 0.0]);
                    let d = corner(low[0], high[1], [0.0, 0.0]);
                    let texture = upload(work.renderer, &other)?;
                    let flat = Flat {
                        pieces: pieces(lens, size, &[a, b, c, a, c, d]),
                        picture: Some(texture),
                        blending: self.blending(&own.material),
                    };
                    let laid = work.add(&mut layer, &mut flats, flat);
                    let laid = laid.and_then(|()| work.lay(&mut layer, &mut flats));
                    work.renderer.destroy_texture(texture)?;
                    laid?;
                }
                Painted::Item { tableau, .. } => {
                    let worn = match tableau {
                        Some(key) => self.layer(work, *key, depth + 1)?,
                        None => None,
                    };
                    if let Some(item) = shown(painting) {
                        layer.cover(&icon::draw(self.library, item, worn.as_ref(), size[0])?);
                    }
                }
                // All of them are drawn together, where the first one is.
                _ if std::mem::replace(&mut people, true) => {}
                _ => {
                    let Painting { lens, lamps, ambient, things, .. } = &**painting;
                    let name = format!("{size:?}{lens:?}{lamps:?}{ambient:?}{things:?}");
                    if !work.scenes.contains_key(&name) {
                        let scene = self.scene(work, painting, size, depth)?;
                        work.scenes.insert(name.clone(), scene);
                    }
                    work.lay(&mut layer, &mut flats)?;
                    layer.cover(&work.scenes[&name]);
                }
            }
        }
        work.lay(&mut layer, &mut flats)?;
        if painting.mask {
            layer.points.iter_mut().for_each(|[r, g, b, _]| [*r, *g, *b] = [1.0; 3]);
        }
        Ok(Some(layer))
    }

    /// Draws the people of a tableau, with nothing behind them.
    fn scene(
        &self,
        work: &mut Work,
        painting: &Painting,
        size: [u32; 2],
        depth: usize,
    ) -> Result<Layer> {
        let action = |action: &Action| match action {
            Action::Named(name) => name.clone(),
            Action::Number(number) => {
                let action = usize::try_from(*number).ok();
                let action = action.and_then(|at| self.library.actions.get(at));
                action.map(|action| action.name.clone()).unwrap_or_default()
            }
        };
        let mut people: Vec<(Person, Vec<&Worn>)> = vec![];
        let mut props = vec![];
        for thing in &painting.things {
            let stand = thing.stand();
            let (position, heading) = (stand.at, heading(stand));
            let person = Person { position, heading, progress: Some(0.0), ..Person::default() };
            match thing {
                Painted::Person { skin, face, items, action: does, .. } => {
                    let skins = &self.library.skins;
                    let skin = skins.get(*skin).or(skins.first());
                    let is_there = |worn: &&Worn| self.library.item(&worn.item).is_ok();
                    let items: Vec<_> = items.iter().filter(is_there).collect();
                    let person = Person {
                        skin: skin.map(|skin| skin.name.clone()).unwrap_or_default(),
                        items: items.iter().map(|worn| worn.item.clone()).collect(),
                        action: action(does),
                        face: Some(*face),
                        puts_away: true,
                        ..person
                    };
                    people.push((person, items));
                }
                Painted::Horse { item, action: does, .. } => {
                    let (items, action) = (vec![item.clone()], action(does));
                    people.push((Person { items, action, horse: true, ..person }, vec![]));
                }
                Painted::Icon { mesh, .. } => {
                    props.push(Prop { mesh: mesh.clone(), position, heading });
                }
                Painted::Mesh { .. } | Painted::Tableau { .. } | Painted::Item { .. } => {}
            }
        }
        let lens = &painting.lens;
        let (at, back) = (Vec3::from(lens.stand.at), Vec3::from(lens.stand.axes[2]));
        // One without perspective stands far away and sees little.
        const AWAY: f32 = 200.0;
        let (eye, near) = match lens.perspective {
            true => (at, lens.near.max(1e-3)),
            false => (at + back * AWAY, AWAY),
        };
        let nearest = if lens.perspective { near.min(100.0) } else { 1.0 };
        let lights = painting.lamps.iter().map(|lamp| {
            // A white surface that faces a light of 1 shows 1.
            let color = lamp.color.map(|part| part * PI);
            if lamp.sun {
                // It shines the way that its front points to.
                let towards = lamp.stand.axes[1].map(|part| -part);
                LightSource::Directional { towards, color, casts_shadow: false }
            } else {
                LightSource::Point { position: lamp.stand.at, color, range: 100.0 }
            }
        });
        let scene = Scene {
            size,
            camera: View {
                eye: eye.into(),
                target: (eye - back).into(),
                fov: (2.0 * (lens.sees[1] / 2.0 / near).atan().to_degrees()).clamp(0.1, 170.0),
                near: nearest,
                far: lens.far.min(3000.0).max(nearest + 1.0),
            },
            lights: lights.collect(),
            sky: painting.ambient,
            ground: painting.ambient,
            background: [0.0; 4],
            floor: 0.0,
            tone_curve: ToneCurve::None,
            encoded: true,
            // Nothing throws a shadow here in the original.
            effects: Effects { shadows: None, ..Effects::default() },
            props,
            ..Scene::default()
        };
        let mut content = Content::new(self.library, &scene)?;
        for (person, items) in people {
            content.person(&person)?;
            for (at, worn) in items.iter().enumerate() {
                let Some(key) = worn.tableau else { continue };
                let Some(layer) = self.layer(work, key, depth + 1)? else { continue };
                let sample = &self.paintings[&key].material;
                let material = content.painted(sample, layer.size, layer.bytes())?;
                content.wear(at, material);
            }
        }
        let renderer = &mut *work.renderer;
        let pace = Pace { per_frame: Duration::MAX };
        let mut stage = Stage::load(renderer, content, &scene, pace, |_, _| Ok(()))?;
        let target = target(renderer, size)?;
        let drawn = (0..PICTURES)
            .try_for_each(|index| stage.render(renderer, target, index, 0.0, None).map(|_| ()));
        let bytes = drawn.and_then(|()| Ok(renderer.read(target)?));
        renderer.destroy_target(target)?;
        stage.destroy(renderer)?;
        Ok(Layer::read(size, &bytes?))
    }
}

/// The item that a picture shows by itself, if it shows one.
fn shown(painting: &Painting) -> Option<Shown<'_>> {
    match &painting.things[..] {
        [Painted::Item { item, modifier, more, materials, .. }] => {
            Some(Shown { item, modifier: *modifier, more, materials })
        }
        _ => None,
    }
}

/// Draws items side by side, each on a thread of its own. None of them wears a tableau.
pub(crate) fn items(library: &Library, paintings: &[&Painting]) -> Vec<Option<Layer>> {
    let draw = |painting: &Painting| {
        let drawn = icon::draw(library, shown(painting)?, None, painting.size[0]);
        drawn.inspect_err(|error| eprintln!("an item is left out: {error:#}")).ok()
    };
    std::thread::scope(|scope| {
        let all: Vec<_> = paintings.iter().map(|own| scope.spawn(move || draw(own))).collect();
        all.into_iter().map(|own| own.join().ok().flatten()).collect()
    })
}

/// Turns triangles into pieces of a sheet.
fn pieces(lens: &Lens, size: [u32; 2], corners: &[Corner]) -> Vec<Piece> {
    let [width, height] = size.map(|edge| edge as f32);
    let piece = |three: &[Corner; 3]| {
        let around = [three[0], three[1], three[2], three[2]];
        let place = |(place, ..): Corner| {
            let ([x, y], _) = seen(lens, place);
            [x * width, y * height]
        };
        let (uvs, colors) = (around.map(|corner| corner.1), around.map(|corner| corner.2));
        Piece { places: around.map(place), uvs, colors, rim: [0; 4] }
    };
    let pieces = corners.as_chunks::<3>().0.iter().map(piece);
    // Scripts can put things to where there are no numbers any more.
    pieces.filter(|piece| piece.places.as_flattened().iter().all(|n| n.is_finite())).collect()
}

fn target(renderer: &mut Renderer, size: [u32; 2]) -> Result<TargetId> {
    let desc = TargetDesc { size, format: TargetFormat::Rgba8, shared: false };
    Ok(renderer.create_target(&desc)?)
}

/// Brings a picture to the graphics card, with smaller ones of it for afar.
pub(crate) fn upload(renderer: &mut Renderer, layer: &Layer) -> Result<TextureId> {
    let smaller = |last: &Layer| last.size.iter().any(|edge| *edge > 1).then(|| last.half());
    let levels = std::iter::successors(Some(layer.clone()), smaller);
    let levels: Vec<_> = levels.map(|level| level.bytes()).collect();
    let levels: Vec<&[u8]> = levels.iter().map(Vec::as_slice).collect();
    let (size, format) = (layer.size, PixelFormat::Rgba8);
    let source = TextureSource::Pixels { size, format, levels: &levels };
    Ok(renderer.create_texture(source, TextureUse::Data)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens(perspective: bool) -> Lens {
        // It stands at -Y, looks along +Y, and Z is up.
        let axes = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]];
        let stand = Stand { at: [0.0, -2.0, 1.0], axes };
        Lens { stand, perspective, sees: [0.2, 0.1], near: 0.1, far: 100.0 }
    }

    #[test]
    fn a_camera_sees_as_much_as_it_says() {
        let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-5;
        // At 0.1 it sees 0.2 across, and at 2 twenty times as much.
        let (place, far) = seen(&lens(true), Vec3::new(1.0, 0.0, 2.0));
        assert!(near(place, [0.75, 0.0]) && (far - 2.0).abs() < 1e-6, "{place:?} {far}");
        let (place, _) = seen(&lens(false), Vec3::new(0.05, 0.0, 1.025));
        assert!(near(place, [0.75, 0.25]), "{place:?}");
    }

    #[test]
    fn layers_cover_and_shade_each_other() {
        let one = |point| Layer::filled([1, 1], point);
        let mut layer = one([1.0, 0.0, 0.0, 1.0]);
        layer.cover(&one([0.0, 1.0, 0.0, 0.25]));
        assert_eq!(layer.points[0], [0.75, 0.25, 0.0, 1.0]);
        layer.shade(&one([1.0, 1.0, 1.0, 0.5]));
        assert_eq!(layer.points[0], [0.75, 0.25, 0.0, 0.5]);
        layer.cover(&one([0.0; 4]));
        assert_eq!(layer.points[0], [0.75, 0.25, 0.0, 0.5]);
    }
}
