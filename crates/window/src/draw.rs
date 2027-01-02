//! From what plugins have put into the world to a picture.

use crate::{
    editing::Portrait,
    map::{Atlas, Labels, making},
    models::{Library, Loaded},
    painter::{Easel, Painted, Turn},
    pictures::{Hung, Levels, Pictures},
    sight,
    sketch::Sketch,
    surfaces::Surfaces,
    waiting::Waiting,
    yard::Yard,
};
use anyhow::Result;
use glam::{Affine3A, Vec3};
use openwarband_effects::BatchKind;
use openwarband_mission::Look;
use openwarband_model::Room;
use openwarband_play::{Batch, Blend, BodyId, Figure, Parameters, Point, Wearer, World};
use openwarband_remaster::Packs;
use openwarband_render::{
    Adapter, Affine, Api, Camera, DeviceOptions, Draw, Effects, Fog, Frame, Indices, JointRange,
    Light, LightKind, Material, MaterialId, MeshData, MeshId, Over, Previous, Renderer, Shadows,
    SheetId, StrokeCorner, StrokeKind, TargetDesc, TargetFormat, TargetId, TextureId,
    TextureSource, TextureUse, TransparentOrder, Vertex,
};
use openwarband_screens::{Drawn, Paint, Paintings, Shelf as _};
use openwarband_script::Folder;
use openwarband_stage::{
    Looks, Sprites,
    map::Chart,
    place::Placed,
    remade::FromPacks,
    resources::Pace,
    scene::{LightSource, Place, Prop, Scene, View},
    shelf::{self, GameShelf},
    stage::{Content, Moment, Other, Stage},
    tableau::Studio,
    things::{Model, Moved},
    visuals::{self, Visuals},
};
use std::{
    collections::{HashMap, hash_map::Entry},
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};

/// A surface on the graphics card.
#[derive(Clone)]
pub(crate) struct Piece {
    mesh: MeshId,
    pub material: MaterialId,
    /// What `material` was made from.
    pub look: Material,
    /// What the material is called.
    pub name: Option<String>,
    tied: Option<Rc<[(usize, Affine3A)]>>,
}

type Pieces = Rc<Vec<Piece>>;

/// Where a body was in the picture before.
struct Seen {
    cuts: u64,
    first: usize,
    count: usize,
}

/// Draws menus, talks and presentations.
struct Screens<'a> {
    shelf: Rc<GameShelf>,
    game: &'a openwarband_assets::Library,
    pictures: shelf::Pictures,
    sheet: SheetId,
    /// What lies on each sheet, if nothing on it changes by itself.
    laid: HashMap<SheetId, Drawn>,
}

impl Screens<'_> {
    /// Puts what is open onto the sheet.
    fn lay(
        &mut self,
        turn: &mut Turn,
        open: &openwarband_screens::Screens,
        size: [u32; 2],
    ) -> Result<()> {
        self.lay_on(self.sheet, turn, open, size)
    }

    fn lay_on(
        &mut self,
        sheet: SheetId,
        turn: &mut Turn,
        open: &openwarband_screens::Screens,
        size: [u32; 2],
    ) -> Result<()> {
        let drawn = self.drawn(open, size);
        if self.laid.get(&sheet) == Some(&drawn) {
            return Ok(());
        }
        self.put(sheet, turn.renderer(), open, &drawn)?;
        // Somebody may paint another tableau in the place of one.
        if !drawn.runs.iter().any(|(paint, _)| matches!(paint, Paint::Tableau(..))) {
            self.laid.insert(sheet, drawn);
        }
        Ok(())
    }

    /// The same for somebody who waits and has the renderer already.
    fn lay_now(
        &mut self,
        renderer: &mut Renderer,
        open: &openwarband_screens::Screens,
        size: [u32; 2],
    ) -> Result<()> {
        let drawn = self.drawn(open, size);
        self.put(self.sheet, renderer, open, &drawn)
    }

    fn drawn(&mut self, open: &openwarband_screens::Screens, size: [u32; 2]) -> Drawn {
        let size = size.map(|edge| edge as f32);
        let draw = || openwarband_screens::draw(open, &*self.shelf, size);
        let drawn = draw();
        // Meshes that are seen for the first time are looked up in between.
        if self.shelf.supply(self.game) { draw() } else { drawn }
    }

    fn put(
        &mut self,
        sheet: SheetId,
        renderer: &mut Renderer,
        open: &openwarband_screens::Screens,
        drawn: &Drawn,
    ) -> Result<()> {
        self.laid.remove(&sheet);
        let Self { shelf, game, pictures, .. } = self;
        let studio = Studio { library: game, shelf, paintings: &open.paintings };
        let (pieces, runs) = pictures.sheet(renderer, &studio, drawn);
        Ok(renderer.update_sheet(sheet, &pieces, &runs)?)
    }
}

/// The sum of all passes, and of those with the triangles of scripts.
pub(crate) fn card(passes: &[(&'static str, f32)]) -> [Duration; 2] {
    ["", "strokes"].map(|only| {
        let some = passes.iter().filter(|(name, _)| name.contains(only));
        Duration::from_secs_f32(some.map(|(_, time)| time).sum::<f32>() / 1e3)
    })
}

/// A camera for a picture in which there is nothing to see but sheets.
fn anywhere() -> Camera {
    Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 0.1, 10.0)
}

/// Draws a sheet with nothing behind it.
fn over_nothing(renderer: &mut Renderer, target: TargetId, sheet: SheetId) -> Result<()> {
    let camera = anywhere();
    let frame = Frame { background: [0.0, 0.0, 0.0, 1.0], ..Frame::new(camera) };
    renderer.render_over(target, &frame, Over { sheets: &[sheet], ..Over::default() })?;
    Ok(())
}

/// Time between two pictures for somebody who waits.
const BETWEEN: Duration = Duration::from_millis(100);
/// Reading the files of a place is this share of it. The graphics card gets them behind that.
const READ: f32 = 0.3;

pub struct Drawer<'a> {
    /// The renderer with what it paints on. Another thread paints with it in between, once there is a window.
    turn: Turn,
    adapter: Adapter,
    size: [u32; 2],
    pub library: Library,
    pub pictures: Pictures,
    pub(crate) surfaces: Surfaces,
    /// What the player sees while a place is loaded, if he is to see that.
    pub(crate) waiting: Option<Waiting>,
    hung: Hung,
    /// The place of the game that is there.
    stage: Option<Stage<'a>>,
    /// The visual pack, while there is no place that wears it.
    worn: Visuals,
    /// The parameters as the visuals of the place have them.
    followed: Option<u64>,
    /// What scripts have added to the picture.
    sight: sight::Shown,
    /// The map of the campaign, the sheet with what is written on it, and whether the player sees it now.
    map: Option<Atlas<'a>>,
    names: Option<SheetId>,
    on_map: bool,
    /// The sheet over everything else, and whether there is anything on it.
    top: Option<SheetId>,
    has_top: bool,
    /// What the last picture came to, and how long it waited for the graphics card.
    drawn: [u64; 3],
    waited: Duration,
    /// Milliseconds that each of its passes has taken, as far as the card tells.
    passes: Vec<(&'static str, f32)>,
    /// What can fly there, by the names of the items.
    missiles: HashMap<String, usize>,
    still: Option<View>,
    /// The moment that the last picture showed, and its camera.
    shown: Option<f32>,
    camera: Option<Camera>,
    /// The same as surfaces count it, which goes on between two steps.
    beat: f32,
    files: HashMap<PathBuf, (Rc<Loaded>, Pieces)>,
    /// Figures that a script described. The key is the address of what is kept beside it.
    figures: HashMap<usize, (Arc<Figure>, Pieces)>,
    yard: Option<Pieces>,
    /// What the screens of a module are made of.
    screens: Option<Screens<'a>>,
    /// Where the last picture was taken from, and which way.
    eye: [Vec3; 2],
    /// What was drawn in the last picture, for its lists.
    moment: Moment,
    /// What goes over the next picture, such as the marks of somebody who changes the scene.
    pub over: Vec<Sprites>,
    seen: HashMap<BodyId, Seen>,
    transforms: HashMap<u64, Affine>,
    joints: Vec<Affine>,
    index: u32,
}

/// Draws and what they need, in the making.
#[derive(Default)]
struct List {
    draws: Vec<Draw>,
    /// Names draws from picture to picture.
    names: Vec<u64>,
    joints: Vec<Affine>,
    before: Vec<Affine>,
}

impl List {
    fn add(&mut self, name: u64, pieces: &[Piece], transform: Affine, joints: JointRange) {
        for (i, piece) in pieces.iter().enumerate() {
            self.names.push(name << 16 | i as u64);
            self.draws.push(Draw {
                mesh: piece.mesh,
                material: piece.material,
                transform,
                color: [1.0; 4],
                joints,
                uv_offset: [0.0; 2],
            });
        }
    }
}

/// The triangles of all drawings, in their order.
fn drawings(world: &World) -> Vec<Sprites> {
    let batches = world.drawings().flat_map(|(_, drawing)| drawing.batches());
    let stroke = |batch: &Batch| {
        let metres = batch.metres;
        let kind = match batch.blend {
            Blend::Mix => StrokeKind::Mix { soft: metres },
            Blend::Add => StrokeKind::Add { soft: metres },
            Blend::Mark => StrokeKind::Mark { reach: metres },
        };
        let corner = |point: &Point| StrokeCorner {
            position: point.position,
            color: point.color.map(|v| v.clamp(0.0, 1.0)),
            uv: [0.0; 2],
        };
        Sprites { kind, picture: None, corners: batch.points.iter().map(corner).collect() }
    };
    batches.map(stroke).collect()
}

impl<'a> Drawer<'a> {
    /// Everything that goes over the surfaces: marks, then flames of the place, what plugins draw
    /// themselves, and the particles of effects.
    fn sprites(
        &mut self,
        world: &World,
        camera: &Camera,
        (time, part): (f32, f64),
    ) -> Result<Vec<Sprites>> {
        let mut out = vec![];
        let mut effects = vec![];
        for batch in world.effects(&openwarband_stage::eye(camera)) {
            let metres = batch.metres;
            let (list, kind) = match batch.kind {
                BatchKind::Mark => (&mut out, StrokeKind::Mark { reach: metres }),
                BatchKind::Mix => (&mut effects, StrokeKind::Mix { soft: metres }),
                BatchKind::Add => (&mut effects, StrokeKind::Add { soft: metres }),
            };
            let picture = self.hung.texture(&mut self.turn, &self.pictures, &batch.sprite)?;
            let corners = batch.corners.iter().map(openwarband_stage::corner).collect();
            list.push(Sprites { kind, picture, corners });
        }
        if let Some(stage) = self.stage.as_mut().filter(|_| !self.on_map) {
            out.extend(stage.flames(camera, time));
        }
        if let Some(map) = self.map.as_mut().filter(|_| self.on_map) {
            out.extend(map.chart.flames(camera, time));
            if let Some(Screens { shelf, pictures, .. }) = &mut self.screens
                && let Some(font) = pictures.font(self.turn.renderer(), shelf)
            {
                let corners = map.names(world, camera, part, shelf.font());
                out.push(Sprites { kind: StrokeKind::Letters, picture: Some(font), corners });
            }
        }
        out.extend(drawings(world));
        out.extend(effects);
        out.append(&mut self.over);
        Ok(out)
    }

    pub fn new(options: &DeviceOptions, size: [u32; 2], still: Option<View>) -> Result<Self> {
        let mut renderer = Renderer::new(options)?;
        let target = Self::target(&mut renderer, size)?;
        let adapter = renderer.adapter().clone();
        Ok(Self {
            turn: Turn::new(Easel { renderer, target, screen: None }),
            adapter,
            size,
            library: Library::default(),
            pictures: Pictures::default(),
            surfaces: Surfaces::new(options.api),
            waiting: None,
            hung: Hung::default(),
            stage: None,
            worn: Visuals::default(),
            followed: None,
            sight: sight::Shown::default(),
            map: None,
            names: None,
            on_map: false,
            top: None,
            has_top: false,
            drawn: [0; 3],
            waited: Duration::ZERO,
            passes: vec![],
            missiles: HashMap::new(),
            still,
            shown: None,
            camera: None,
            beat: 0.0,
            files: HashMap::new(),
            figures: HashMap::new(),
            yard: None,
            screens: None,
            moment: Moment::default(),
            over: vec![],
            eye: [Vec3::ZERO, Vec3::Y],
            seen: HashMap::new(),
            transforms: HashMap::new(),
            joints: vec![],
            index: 0,
        })
    }

    /// Draws the screens of a module from here on.
    pub fn show_screens(&mut self, shelf: Rc<GameShelf>, game: &'a openwarband_assets::Library) {
        let (sheet, pictures) = (self.turn.renderer().create_sheet(), shelf::Pictures::default());
        self.screens = Some(Screens { shelf, game, pictures, sheet, laid: HashMap::new() });
    }

    pub fn has_screens(&self) -> bool {
        self.screens.is_some()
    }

    /// Lays this over everything else, from the next picture on until the next time, but not while the player is asked
    /// for something that nobody may hide. Nothing without screens.
    pub fn write_over(&mut self, open: Option<&openwarband_screens::Screens>) -> Result<()> {
        let open = open.zip(self.screens.as_mut());
        self.has_top = open.is_some();
        let Some((open, screens)) = open else { return Ok(()) };
        let sheet = *self.top.get_or_insert_with(|| self.turn.renderer().create_sheet());
        screens.lay_on(sheet, &mut self.turn, open, self.size)
    }

    /// Puts what the module shows at this moment onto its sheet.
    fn lay_screens(&mut self, world: &World) -> Result<()> {
        match (&mut self.screens, &world.module) {
            (Some(screens), Some(module)) => {
                screens.lay(&mut self.turn, &module.machine.screens, self.size)
            }
            _ => Ok(()),
        }
    }

    /// Draws a tableau: width and height, and its points from the upper left corner. None without screens.
    pub fn tableau(
        &mut self,
        paintings: &Paintings,
        key: (i64, i64),
    ) -> Result<Option<([u32; 2], Vec<u8>)>> {
        let Some(Screens { shelf, game, pictures, .. }) = &mut self.screens else {
            return Ok(None);
        };
        let studio = Studio { library: game, shelf, paintings };
        studio.pixels(self.turn.renderer(), pictures, key)
    }

    /// Shows the map of the campaign, or the place again.
    pub fn show_map(&mut self, shown: bool) {
        if self.on_map != shown {
            (self.on_map, self.index) = (shown, 0);
        }
    }

    /// Lets go of the map, so that it is loaded again when somebody wants to see it.
    pub fn forget_map(&mut self) -> Result<()> {
        match self.map.take() {
            Some(map) => Ok(map.chart.destroy(self.turn.renderer())?),
            None => Ok(()),
        }
    }

    /// What packs have in place of things on the map.
    pub fn map_remade(&self) -> Option<&FromPacks> {
        self.map.as_ref().map(|map| map.chart.remade())
    }

    /// Loads the map of the module in this folder, unless it is there and made in the way that the parameters
    /// say. True if it was loaded.
    pub fn load_map(
        &mut self,
        game: &'a openwarband_assets::Library,
        module: &Folder,
        packs: impl FnOnce() -> Packs,
        parameters: &Parameters,
    ) -> Result<bool> {
        let making = making(parameters);
        if self.map.as_ref().is_some_and(|map| map.chart.making == making) {
            return Ok(false);
        }
        if let Some(map) = self.map.take() {
            map.chart.destroy(self.turn.renderer())?;
        }
        let chart = Chart::load(self.turn.renderer(), game, module, packs(), making)?;
        println!("the map: {:?}", chart.load_report());
        self.map = Some(Atlas::new(chart));
        self.index = 0;
        Ok(true)
    }

    /// Writes what belongs to the map onto its sheet.
    fn lay_names(&mut self, world: &World) -> Result<()> {
        let map = self.map.as_ref().filter(|_| self.on_map);
        let (Some(screens), Some(map)) = (&mut self.screens, map) else { return Ok(()) };
        let Some(module) = &world.module else { return Ok(()) };
        let Screens { shelf, game, pictures, .. } = screens;
        let paintings = &module.machine.screens.paintings;
        let studio = Studio { library: game, shelf, paintings };
        let labels = Labels { shelf: &**shelf, size: self.size.map(|edge| edge as f32) };
        let (pieces, runs) =
            pictures.sheet(self.turn.renderer(), &studio, &map.told(world, &labels));
        let sheet = *self.names.get_or_insert_with(|| self.turn.renderer().create_sheet());
        Ok(self.turn.renderer().update_sheet(sheet, &pieces, &runs)?)
    }

    /// Puts up a place of the game, in its own light.
    pub fn enter(&mut self, game: &'a openwarband_assets::Library, scene: &Scene) -> Result<()> {
        self.enter_with(Content::new(game, scene)?, scene)
    }

    /// The same with more in it.
    pub fn enter_with(&mut self, content: Content<'a>, scene: &Scene) -> Result<()> {
        self.leave()?;
        let Self { turn, screens, waiting, size, .. } = self;
        let Easel { renderer, target, screen } = turn.take();
        // Somebody who waits sees how it goes.
        let mut waits = waiting.as_mut().zip(screens.as_mut()).zip(*screen);
        let per_frame = waits.as_ref().map_or(Duration::MAX, |_| BETWEEN);
        let mut stage =
            Stage::load(renderer, content, scene, Pace { per_frame }, |renderer, share| {
                let Some(((waiting, screens), screen)) = &mut waits else { return Ok(()) };
                let seen = waiting.at(READ + (1.0 - READ) * share);
                screens.lay_now(renderer, seen, *size)?;
                over_nothing(renderer, *target, screens.sheet)?;
                Ok(renderer.show(*screen, *target)?)
            })?;
        stage.visuals = std::mem::take(&mut self.worn);
        self.followed = None;
        let missing = &stage.content().catalog.missing;
        if !missing.is_empty() {
            println!("not in the game: {missing:?}");
        }
        println!("{:?}", stage.load_report());
        self.stage = Some(stage);
        Ok(())
    }

    /// Shows how much of a place is read, before the graphics card gets any of it. That is a share of the whole.
    /// Without a window nobody waits.
    pub(crate) fn wait(&mut self, share: f32) -> Result<()> {
        let Self { turn, screens, waiting, size, .. } = self;
        let Easel { renderer, target, screen } = turn.take();
        if let (Some(waiting), Some(screens), Some(screen)) = (waiting, screens, *screen) {
            screens.lay_now(renderer, waiting.at(READ * share), *size)?;
            over_nothing(renderer, *target, screens.sheet)?;
            renderer.show(screen, *target)?;
        }
        Ok(())
    }

    /// Pictures do not wait from now on for what is still being made. Somebody looks at them one after the other.
    pub fn hurry(&mut self) {
        self.surfaces.patient = false;
    }

    /// The place of the game that is there.
    pub fn stage_mut(&mut self) -> Option<&mut Stage<'a>> {
        self.stage.as_mut()
    }

    /// Makes ready how an item looks when it flies, by its name in `item_kinds1.txt`.
    pub(crate) fn bring_missile(&mut self, item: String) -> Result<()> {
        if let (Some(stage), Entry::Vacant(new)) = (&mut self.stage, self.missiles.entry(item)) {
            let number = stage.bring_missile(new.key())?;
            new.insert(number);
        }
        Ok(())
    }

    /// Makes ready how a thing looks that scripts have put up.
    pub(crate) fn bring_thing(&mut self, thing: &Model) {
        if let Some(stage) = &mut self.stage
            && let Err(error) = stage.bring_thing(thing)
        {
            println!("{error:#}");
        }
    }

    /// Gets what those who have come are made of, see [`Stage::supply`]. That may take so long, or as long as it takes.
    pub(crate) fn supply(&mut self, share: Option<Duration>) -> Result<()> {
        if let Some(stage) = self.stage.as_mut().filter(|stage| stage.is_short()) {
            let renderer = self.turn.renderer();
            // From here on. Until now the painter may have had it.
            stage.supply(renderer, share.map(|share| Instant::now() + share))?;
        }
        Ok(())
    }

    /// Forgets the pictures before, so that the next one does not depend on them.
    pub fn begin_again(&mut self) {
        self.index = 0;
    }

    /// Takes pictures from here instead of from where the plugins want to.
    pub fn look_from(&mut self, still: Option<View>) -> Option<View> {
        std::mem::replace(&mut self.still, still)
    }

    /// Where the last picture was taken from, and which way.
    pub fn eye(&self) -> [Vec3; 2] {
        self.eye
    }

    pub fn leave(&mut self) -> Result<()> {
        self.index = 0;
        self.turn.forget();
        self.missiles.clear();
        let Some(mut stage) = self.stage.take() else { return Ok(()) };
        self.worn = std::mem::take(&mut stage.visuals);
        stage.destroy(self.turn.renderer())
    }

    /// Puts a visual pack on, in place of the one from before.
    pub(crate) fn wear(&mut self, folder: &Path, read: visuals::Read) -> Result<()> {
        self.followed = None;
        let visuals = self.stage.as_mut().map_or(&mut self.worn, |stage| &mut stage.visuals);
        visuals.put(self.turn.renderer(), folder, read)
    }

    /// Takes the visual pack off.
    pub(crate) fn take_off(&mut self) -> Result<()> {
        self.followed = None;
        let visuals = self.stage.as_mut().map_or(&mut self.worn, |stage| &mut stage.visuals);
        visuals.remove(self.turn.renderer())
    }

    /// Milliseconds that each pass of the last picture has taken, as far as the card tells.
    pub(crate) fn pass_times(&self) -> &[(&'static str, f32)] {
        &self.passes
    }

    /// The name of the scene that is there.
    pub(crate) fn scene(&self) -> Option<&str> {
        self.stage.as_ref()?.scene.place.as_ref().map(|place| &*place.scene)
    }

    /// Takes the present parameters over into the picture.
    fn follow(&mut self, world: &World) -> Result<()> {
        let changes = world.parameters.changes();
        let Some(stage) = self.stage.as_mut().filter(|_| self.followed != Some(changes)) else {
            return Ok(());
        };
        self.followed = Some(changes);
        stage.follow(&world.parameters);
        if stage.visuals.any() {
            self.turn.renderer().prepare_visuals(visuals::on_threads)?;
        }
        Ok(())
    }

    /// What the surfaces of the place of the game look like.
    pub fn looks(&self) -> Option<Looks> {
        self.stage.as_ref().map(Stage::looks)
    }

    /// The place of the game that is there, in the light that it has now.
    pub fn place(&self) -> Option<Place> {
        self.stage.as_ref()?.scene.place.clone()
    }

    /// What packs have in place of what it had.
    pub fn remade(&self) -> Option<&FromPacks> {
        self.stage.as_ref().map(|stage| stage.content().remade())
    }

    /// What is in the place of the game.
    pub fn placed(&self) -> Option<&Placed> {
        self.stage.as_ref()?.content().place.as_ref()
    }

    /// How much haze lies between near and far things, for pictures from far away. The answer is what it was.
    pub fn set_haze(&mut self, density: f32) -> Option<f32> {
        let stage = self.stage.as_mut()?;
        Some(std::mem::replace(&mut stage.scene.fog_density, density))
    }

    /// Small square pictures of things, each by itself. What has no mesh is empty.
    pub fn portraits(
        &mut self,
        game: &'a openwarband_assets::Library,
        things: &[Portrait],
        edge: u32,
    ) -> Result<Vec<Vec<u8>>> {
        /// Metres from one to the next, so that none is seen beside another.
        const APART: f32 = 400.0;
        let place = |i: usize| [(i + 1) as f32 * APART, 0.0, 0.0];
        let props = things.iter().enumerate().filter_map(|(i, thing)| {
            let mesh = thing.mesh.clone().filter(|mesh| game.meshes(mesh).is_ok())?;
            Some(Prop { mesh, position: place(i), heading: 0.0 })
        });
        let size = [edge; 2];
        let scene = Scene {
            size,
            props: props.collect(),
            // From behind whoever looks, so that dark and thin things are seen as well.
            lights: vec![LightSource::Directional {
                towards: [0.35, -0.75, 0.8],
                color: [4.2, 4.1, 3.9],
                casts_shadow: true,
            }],
            sky: [1.1, 1.15, 1.2],
            ground: [0.7, 0.68, 0.65],
            background: [0.84, 0.87, 0.9, 1.0],
            ..Scene::default()
        };
        let mut stage = Stage::new(self.turn.renderer(), game, &scene)?;
        let target = Self::target(self.turn.renderer(), size)?;
        let mut pictures = vec![];
        for (i, thing) in things.iter().enumerate() {
            let [x, y, z] = thing.size.map(|v| v.max(0.02));
            let radius = (x * x + y * y + z * z).sqrt() / 2.0;
            let middle = Vec3::from(place(i)) + Vec3::from(thing.middle);
            let far = radius / 20f32.to_radians().sin();
            let eye = middle + Vec3::new(0.55, -0.7, 0.45).normalize() * far;
            stage.scene.camera = View {
                eye: eye.into(),
                target: middle.into(),
                fov: 40.0,
                near: (far - radius).max(far * 0.02),
                far: far + radius * 40.0,
            };
            for index in 0..4 {
                stage.render(self.turn.renderer(), target, index, 0.0, None)?;
            }
            pictures.push(self.turn.renderer().read(target)?);
        }
        self.turn.renderer().destroy_target(target)?;
        stage.destroy(self.turn.renderer())?;
        Ok(pictures)
    }

    fn target(renderer: &mut Renderer, size: [u32; 2]) -> Result<TargetId> {
        let desc = TargetDesc { size, format: TargetFormat::Bgra8, shared: false };
        Ok(renderer.create_target(&desc)?)
    }

    pub fn adapter(&self) -> String {
        format!("{:?}", self.adapter)
    }

    /// The name of the graphics card, and what it is spoken to with.
    pub fn card_and_api(&self) -> (&str, Api) {
        (&self.adapter.name, self.adapter.api)
    }

    /// The draws of the last picture that the camera or a light saw, all its draws, and the triangles of all
    /// passes.
    pub fn drawn(&self) -> [u64; 3] {
        self.drawn
    }

    /// How much of the time for the last picture went by until the graphics card was done with one before.
    pub fn waited(&self) -> Duration {
        self.waited
    }

    pub fn resize(&mut self, size: [u32; 2]) -> Result<()> {
        if size != self.size && size[0] > 0 && size[1] > 0 {
            let Easel { renderer, target, .. } = self.turn.take();
            renderer.destroy_target(*target)?;
            *target = Self::target(renderer, size)?;
            self.size = size;
            self.index = 0;
        }
        Ok(())
    }

    fn upload(renderer: &mut Renderer, loaded: &Loaded) -> Result<Pieces> {
        let mut images: HashMap<(usize, TextureUse), Option<TextureId>> = HashMap::new();
        let mut pieces = vec![];
        for part in &loaded.parts {
            let mut get = |map: Option<(usize, TextureUse)>| {
                let (image, usage) = map?;
                *images
                    .entry((image, usage))
                    .or_insert_with(|| texture(renderer, &loaded.model.images[image], usage))
            };
            let maps = part.maps;
            let (color, data) = (
                |map: Option<usize>| map.map(|image| (image, TextureUse::Color)),
                |map: Option<usize>| map.map(|image| (image, TextureUse::Data)),
            );
            let material = Material {
                base_color: get(color(maps.color)),
                normal: get(data(maps.normal)),
                specular: get(maps.specular),
                occlusion: get(data(maps.occlusion)),
                emission_map: get(color(maps.emission)),
                ..part.material
            };
            let data = MeshData {
                vertices: &part.vertices,
                indices: Indices::U32(&part.indices),
                dynamic: false,
            };
            pieces.push(Piece {
                mesh: renderer.create_mesh(&data)?,
                material: renderer.create_material(&material)?,
                look: material,
                name: part.look.map(|look| loaded.model.materials[look].name.clone()),
                tied: part.tied.as_deref().map(Into::into),
            });
        }
        Ok(Rc::new(pieces))
    }

    fn file(&mut self, path: &Path) -> Result<Pieces> {
        // Looks now and then whether the file has changed.
        let known = self.files.get(path);
        if let Some((_, pieces)) = known.filter(|_| !self.index.is_multiple_of(32)) {
            return Ok(pieces.clone());
        }
        let loaded = self.library.load(path)?;
        if let Some((_, pieces)) = known.filter(|(old, _)| Rc::ptr_eq(old, &loaded)) {
            return Ok(pieces.clone());
        }
        let pieces = Self::upload(self.turn.renderer(), &loaded)?;
        if let Some((_, old)) = self.files.insert(path.to_owned(), (loaded, pieces.clone())) {
            self.destroy(&old)?;
        }
        Ok(pieces)
    }

    fn destroy(&mut self, pieces: &[Piece]) -> Result<()> {
        for piece in pieces {
            self.turn.renderer().destroy_mesh(piece.mesh)?;
            self.surfaces.forget(self.turn.renderer(), piece.material)?;
            self.turn.renderer().destroy_material(piece.material)?;
        }
        Ok(())
    }

    fn figure(&mut self, figure: &Arc<Figure>) -> Result<Pieces> {
        if let Some(file) = &figure.file {
            return self.file(file);
        }
        let key = Arc::as_ptr(figure) as usize;
        if let Some((_, pieces)) = self.figures.get(&key) {
            return Ok(pieces.clone());
        }
        let mut pieces = vec![];
        for part in &figure.parts {
            let vertices: Vec<Vertex> = part
                .corners
                .iter()
                .map(|c| Vertex {
                    position: c.position,
                    normal: c.normal,
                    tangent: [0.0; 4],
                    uv: [0.0; 2],
                    color: [c.color[0], c.color[1], c.color[2], 255],
                    joints: c.bones,
                    weights: c.weights,
                })
                .collect();
            if vertices.is_empty() {
                continue;
            }
            let [r, g, b] = part.color;
            let material = Material {
                color: [r, g, b, 1.0],
                roughness: part.roughness.clamp(0.0, 1.0),
                reflectance: [part.reflectance; 3],
                unlit: part.glows,
                two_sided: part.two_sided,
                ..Material::default()
            };
            let name = Some(part.material.clone());
            pieces.push(Piece { name, ..self.piece(&vertices, &material)? });
        }
        let pieces = Rc::new(pieces);
        self.figures.insert(key, (figure.clone(), pieces.clone()));
        Ok(pieces)
    }

    fn piece(&mut self, vertices: &[Vertex], material: &Material) -> Result<Piece> {
        let indices: Vec<u32> = (0..vertices.len() as u32).collect();
        let data = MeshData { vertices, indices: Indices::U32(&indices), dynamic: false };
        Ok(Piece {
            mesh: self.turn.renderer().create_mesh(&data)?,
            material: self.turn.renderer().create_material(material)?,
            look: *material,
            name: None,
            tied: None,
        })
    }

    pub fn put_up(&mut self, yard: &Yard, two_sided: bool) -> Result<()> {
        let material = Material { roughness: 0.9, two_sided, ..Material::default() };
        self.yard = Some(Rc::new(vec![self.piece(&yard.vertices, &material)?]));
        Ok(())
    }

    /// Gives the draws from `first` on, one for each piece of a model, the surfaces that plugins have put
    /// on it.
    fn dress(
        &mut self,
        world: &World,
        wearer: Wearer,
        pieces: &[Piece],
        (list, first): (&mut List, usize),
        when: (u64, f64),
    ) {
        if world.worn(wearer).is_empty() {
            return;
        }
        for (at, piece) in (first..).zip(pieces) {
            let which = (list.names[at], at as u32);
            let turn = &mut self.turn;
            let surfaces = &mut self.surfaces;
            list.draws[at].material = surfaces.material(turn, world, wearer, piece, which, when);
        }
    }

    /// Draws the moment that lies `part` of the way from the step before `step` to `step`.
    pub fn draw(&mut self, world: &World, step: u64, part: f64) -> Result<()> {
        let sketch = self.sketch(world, (step, part), false)?;
        let Easel { renderer, target, .. } = self.turn.take();
        let report = sketch.draw(renderer, *target)?;
        self.passes.clear();
        self.passes.extend(renderer.gpu_times());
        let triangles = report.passes.iter().map(|pass| pass.triangles).sum();
        self.drawn = [report.visible as u64, report.draws as u64, triangles];
        self.waited = report.waited;
        self.moment = sketch.moment;
        self.surfaces.end(&mut self.turn)?;
        Ok(())
    }

    /// Lets another thread draw from here on what it is told, and show it in the window.
    pub(crate) fn let_paint(&mut self) -> Result<()> {
        self.turn.let_paint()
    }

    /// Whether pictures wait for the screen from now on, and how far they are apart at least.
    pub(crate) fn set_pace(&mut self, synced: bool, period: Option<Duration>) -> Result<()> {
        self.turn.set_period(period);
        let Easel { renderer, screen, .. } = self.turn.take();
        Ok(screen.map_or(Ok(()), |screen| renderer.set_synced(screen, synced))?)
    }

    /// Tells the painter how everything is at this step, to which it gets in the time `span`.
    pub(crate) fn tell(&mut self, world: &World, step: u64, span: Duration) -> Result<()> {
        let sketch = self.sketch(world, (step, 1.0), true)?;
        self.moment = self.turn.tell(sketch, span).unwrap_or_default();
        self.surfaces.end(&mut self.turn)?;
        Ok(())
    }

    /// Lets the painter go on, after everything that needed the renderer.
    pub(crate) fn end_turn(&mut self) {
        self.turn.end();
    }

    /// What has been painted since the last time, and why there was nothing in the end.
    pub(crate) fn painted(&mut self) -> (Vec<Painted>, Option<String>) {
        let (painted, trouble) = self.turn.painted();
        if let Some(last) = painted.last() {
            self.passes.clone_from(&last.passes);
            (self.drawn, self.waited) = (last.drawn, last.waiting);
        }
        (painted, trouble)
    }

    /// Draws the step as the painter does once it gets there.
    #[cfg(test)]
    pub(crate) fn draw_as_told(&mut self, world: &World, step: u64) -> Result<()> {
        let index = self.index;
        let sketch = self.sketch(world, (step, 1.0), true)?;
        let Easel { renderer, target, .. } = self.turn.take();
        let (shares, mut between) = ([1.0, 0.0], Default::default());
        let frame = sketch.between(shares, index, &mut between);
        sketch.draw_between(renderer, *target, (&frame, shares), &between)?;
        self.surfaces.end(&mut self.turn)?;
        Ok(())
    }

    /// What there is to see at that moment. If it `is_told` to the painter, that one gets to know where everything was
    /// before.
    fn sketch(&mut self, world: &World, (step, part): (u64, f64), is_told: bool) -> Result<Sketch> {
        self.follow(world)?;
        let time = step as f32 / 60.0;
        let before = self.shown.filter(|_| self.index > 0);
        let view = world.shaken_view();
        let camera = match (&self.still, &self.stage) {
            (Some(view), _) => view.seen_at(self.size),
            (None, stage) => {
                let (eye, forward) = (view.place.as_vec3(), view.forward().as_vec3());
                let aspect = self.size[0] as f32 / self.size[1] as f32;
                let depth = stage.as_ref().map(|stage| &stage.scene.camera);
                let (near, far) = match depth {
                    _ if self.on_map => (0.2, world.parameters.value("map.far") as f32),
                    Some(view) => (view.near, view.far),
                    None => (0.08, 900.0),
                };
                Camera::look_at(eye, eye + forward, view.fov as f32, aspect, near, far)
            }
        };
        self.eye = [camera.position, camera.forward].map(Vec3::from);
        if let Some(stage) = &mut self.stage {
            let module = world.module.as_ref().filter(|own| own.machine.mission.is_some());
            let talks = module.is_some_and(|own| own.machine.state.campaign.shown.talk.is_some());
            (stage.scene.size, stage.talks) = (self.size, talks);
            let (crowd, is_own) = (world.crowd(), self.still.is_none());
            stage.stand(|agent, places, own| {
                let Some(crowd) = crowd else { return false };
                let Some(stands) = crowd.stand(agent, part) else { return false };
                (own.place, own.share) = (stands.place, stands.share);
                own.poses.clone_from(stands.poses);
                let things = places.iter().enumerate();
                let away = things.filter(|(_, place)| !crowd.shows(agent, **place));
                own.put_away.clear();
                own.put_away.extend(away.map(|(item, _)| item));
                own.left.clear();
                own.left.extend(places.iter().map(|place| crowd.left(agent, *place)));
                own.headless = is_own && crowd.sees_through(agent);
                (own.level, own.hidden) = crowd.drawn_as(agent);
                (own.horse, own.is_player) = (crowd.horse(agent), crowd.is_player(agent));
                true
            });
            // The painter shows them on their way from the step before.
            let begun = |place: Affine3A| is_told.then_some(place);
            let missiles = world.missiles(part).zip(world.missiles(0.0));
            stage.fly(missiles.filter_map(|(own, before)| {
                Some((*self.missiles.get(own.item)?, own.place, begun(before.place)))
            }));
            let moved = world.things(part).zip(world.things(0.0)).map(|(own, before)| Moved {
                thing: own.thing,
                seen: model_of(&own).map(|model| (model, own.place)),
                from: begun(before.place),
                level: own.level,
            });
            stage.arrange(moved);
            if let Some(sight) = world.sight()
                && let Some(place) = &stage.scene.place
                && stage.change_weather(&sight::place(place, &sight.weather))?
            {
                self.followed = None;
            }
            self.sight.follow(stage, world, (&camera, time));
        }
        if let Some(map) = self.map.as_mut().filter(|_| self.on_map) {
            map.follow(self.turn.renderer(), world, (step, part), time, camera.position.into())?;
        }
        let map = self.map.as_ref().filter(|_| self.on_map);
        // Otherwise it costs as much as the picture itself, for nothing.
        let looks_back = map.is_some() || self.stage.as_ref().is_none_or(Stage::asks_before);
        // The painter begins where everything was before.
        let asks_before = looks_back || is_told;
        let mut list = List::default();
        // What throws a shadow of its own, by its name: its draws and its joints in the list, and where it is and was.
        let mut casts: Vec<(u64, [Range<usize>; 2], [Vec3; 2])> = vec![];
        if let Some(yard) = self.yard.clone() {
            list.add(0, &yard, Affine::IDENTITY, JointRange::default());
        }
        for (id, model) in world.models() {
            let pieces = self.file(&model.file)?;
            let name = 1 << 32 | u64::from(id.0);
            let first = list.draws.len();
            list.add(name, &pieces, model.place.into(), JointRange::default());
            self.dress(world, Wearer::Model(id), &pieces, (&mut list, first), (step, part));
            let place = Affine::from(model.place).translation();
            let was = self.transforms.get(&name).map_or(place, Affine::translation);
            casts.push((name, [first..list.draws.len(), 0..0], [place, was]));
        }
        let mut seen = HashMap::new();
        let mut moved = vec![];
        for (id, body) in world.bodies().filter(|(_, body)| body.posed()) {
            let pieces = self.figure(&body.figure)?;
            moved.clear();
            moved.extend(body.joints(step, part));
            let first = list.joints.len();
            // One block for the bones, and one for each piece whose skin was tied on elsewhere.
            list.joints.extend(moved.iter().map(|m| Affine::from(*m)));
            for (i, piece) in pieces.iter().enumerate() {
                let range = match &piece.tied {
                    None => JointRange { first: first as u32, count: moved.len() as u32 },
                    Some(ties) => {
                        let first = list.joints.len() as u32;
                        list.joints
                            .extend(ties.iter().map(|(b, tie)| Affine::from(moved[*b] * *tie)));
                        JointRange { first, count: ties.len() as u32 }
                    }
                };
                let name = 2 << 32 | u64::from(id.0) << 8 | i as u64;
                list.add(name, std::slice::from_ref(piece), Affine::IDENTITY, range);
            }
            let own = list.draws.len() - pieces.len();
            self.dress(world, Wearer::Body(id), &pieces, (&mut list, own), (step, part));
            let count = list.joints.len() - first;
            // The motion of each point leads from the last picture to this one, unless the body got
            // here without moving.
            let (cuts, now) = (body.cuts(), first..first + count);
            match self.seen.get(&id) {
                Some(old) if old.cuts == cuts && old.count == count => {
                    list.before.extend(&self.joints[old.first..old.first + count]);
                }
                _ => list.before.extend_from_slice(&list.joints[now.clone()]),
            }
            if let (Some(place), Some(was)) = (list.joints.get(first), list.before.get(first)) {
                let places = [place, was].map(Affine::translation);
                casts.push((2 << 32 | u64::from(id.0) << 8, [own..list.draws.len(), now], places));
            }
            seen.insert(id, Seen { cuts, first, count });
        }
        if let Some(stage) = self.stage.as_mut().filter(|_| !self.on_map) {
            let others = casts.into_iter().map(|(name, [draws, joints], [place, before])| Other {
                name,
                place,
                before,
                draws: &list.draws[draws],
                first: joints.start as u32,
                joints: &list.joints[joints],
            });
            let others: Vec<_> = others.collect();
            if stage.lacks_shadows() {
                stage.shade_scene(self.turn.renderer())?;
            }
            stage.shade_people(&camera, time, &others);
        }
        let map = self.map.as_ref().filter(|_| self.on_map);
        let mut moment = match (map, &self.stage) {
            (Some(map), _) => map.chart.moment(time, before),
            (None, Some(stage)) if !self.on_map => {
                let before = before.filter(|_| asks_before);
                stage.moment_in(std::mem::take(&mut self.moment), &camera, time, before)
            }
            _ => Moment::default(),
        };
        // The people of the place have the first joints.
        let taken = moment.joints.len() as u32;
        for draw in list.draws.iter_mut().filter(|draw| draw.joints.count > 0) {
            draw.joints.first += taken;
        }
        self.lay_screens(world)?;
        self.lay_names(world)?;
        let sprites = self.sprites(world, &camera, (time, part))?;
        let earlier = list.names.iter().zip(&list.draws);
        let earlier = earlier
            .map(|(name, draw)| self.transforms.get(name).copied().unwrap_or(draw.transform));
        if asks_before {
            moment.transforms_before.extend(earlier);
            moment.joints_before.extend(&list.before);
        }
        let beat = ((step as f64 - 1.0 + part) / 60.0).max(0.0) as f32;
        let beats = [beat, if before.is_some() { self.beat } else { beat }];
        let painted = self.surfaces.values(moment.draws.len() as u32, beats);
        moment.draws.extend(&list.draws);
        moment.joints.extend(&list.joints);
        let map = self.map.as_ref().filter(|_| self.on_map);
        let frame = match (map, &self.stage) {
            (Some(map), _) => map.chart.frame(camera, &moment, self.index, time, before),
            (None, Some(stage)) if !self.on_map => {
                stage.frame(camera, &moment, self.index, time, before)
            }
            _ => plain_frame(camera, &moment, self.index, time, before),
        };
        let mut sketch = Sketch::new(&frame);
        let veil = self.sight.veil(&mut self.turn, world, self.size)?;
        // Menus lie over the names on the map.
        let names = self.names.filter(|_| self.on_map);
        let screens = self.screens.iter().map(|screens| screens.sheet);
        // A module may have its own page for the numbers, and with that it could hide what the player is asked.
        let asks = world.module.as_ref().is_some_and(|own| own.machine.screens.has_sealed());
        let top = self.top.filter(|_| self.has_top && !asks);
        let sheets: Vec<_> = veil.into_iter().chain(names).chain(screens).chain(top).collect();
        self.beat = beat;
        self.index += 1;
        self.shown = Some(time);
        self.seen = seen;
        self.transforms =
            list.names.iter().copied().zip(list.draws.iter().map(|d| d.transform)).collect();
        self.joints = list.joints;
        // Figures that no body uses any more.
        let gone: Vec<usize> = self
            .figures
            .iter()
            .filter(|(_, (f, _))| Arc::strong_count(f) == 1)
            .map(|(k, _)| *k)
            .collect();
        for key in gone {
            if let Some((_, pieces)) = self.figures.remove(&key) {
                self.destroy(&pieces)?;
            }
        }
        sketch.before = self.camera.replace(camera).zip(before);
        sketch.looks_back = looks_back;
        (sketch.moment, sketch.painted) = (moment, painted);
        (sketch.sprites, sketch.sheets) = (sprites, sheets);
        Ok(sketch)
    }

    /// # Safety
    /// The window has to live as long as this.
    pub unsafe fn open(
        &mut self,
        window: &(impl HasWindowHandle + HasDisplayHandle),
        synced: bool,
    ) -> Result<()> {
        // SAFETY: as the caller promises.
        let screen = unsafe { self.turn.renderer().create_screen(window, self.size, synced)? };
        self.turn.take().screen = Some(screen);
        Ok(())
    }

    /// Shows the last picture in the window.
    pub fn show(&mut self) -> Result<()> {
        let Easel { renderer, target, screen } = self.turn.take();
        if let Some(screen) = screen {
            renderer.show(*screen, *target)?;
        }
        Ok(())
    }

    /// Rows from the top, blue first.
    pub fn pixels(&mut self) -> Result<Vec<u8>> {
        let Easel { renderer, target, .. } = self.turn.take();
        Ok(renderer.read(*target)?)
    }

    /// How long the graphics card worked on the latest picture that it has finished, and on the
    /// triangles of scripts in it.
    pub fn card(&self) -> [Duration; 2] {
        card(&self.passes)
    }

    /// Prints what the driver has found, if it was asked to look.
    pub fn report(&mut self) {
        if self.adapter.validation {
            let messages = self.turn.renderer().messages();
            println!("the driver has {} complaints", messages.len());
            messages.iter().for_each(|message| println!("{message}"));
        }
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }
}

/// The light where there is no place of the game: a clear day.
/// What a thing of a mission looks like now.
pub(crate) fn model_of(own: &openwarband_play::Moved) -> Option<Model> {
    Some(match own.look? {
        Look::Prop(name) if own.frame.is_some() || !own.paints.is_empty() => {
            Model::Changed { prop: name.into(), frame: own.frame, paints: own.paints.clone() }
        }
        look => model(look),
    })
}

/// What a thing of a mission looks like by its table, for the stage.
pub(crate) fn model(look: Look) -> Model {
    match look {
        Look::Prop(name) => Model::Prop(name.into()),
        Look::Item(name) => Model::Item(name.into()),
    }
}

fn plain_frame(
    camera: Camera,
    moment: &Moment,
    index: u32,
    time: f32,
    before: Option<f32>,
) -> Frame<'_> {
    const SUN: [Light; 1] = [Light {
        kind: LightKind::Directional,
        place: [0.5436758, -0.4448256, 0.711721],
        color: [4.6, 4.1, 3.4],
        range: 0.0,
        casts_shadow: true,
    }];
    let sky = [0.42, 0.52, 0.68];
    let previous =
        Previous { transforms: &moment.transforms_before, joints: &moment.joints_before };
    Frame {
        lights: &SUN,
        sky: [0.62, 0.72, 0.92],
        ground: [0.26, 0.23, 0.2],
        fog: Fog { color: sky, density: 0.0028, ..Fog::default() },
        background: [sky[0], sky[1], sky[2], 1.0],
        time,
        index,
        effects: Effects {
            shadows: Some(Shadows { distance: 70.0, ..Shadows::default() }),
            ..Effects::default()
        },
        joints: &moment.joints,
        draws: &moment.draws,
        order: TransparentOrder::AsGiven,
        previous: before.map(|_| previous),
        ..Frame::new(camera)
    }
}

/// Nothing for an image that cannot be shown. The model has one colour, or is smooth, without it.
fn texture(
    renderer: &mut Renderer,
    image: &openwarband_model::Image,
    usage: TextureUse,
) -> Option<TextureId> {
    let made = match image.dds() {
        Some(dds) => renderer.create_texture(TextureSource::Dds(dds), usage).map_err(Into::into),
        None => image
            .decode(false, &Room::default())
            .map_err(Into::into)
            .and_then(|pixels| Levels::of(pixels, usage)?.upload(renderer, usage)),
    };
    made.inspect_err(|error| eprintln!("the image `{}` is left out: {error}", image.name)).ok()
}

#[test]
fn the_camera_behind_the_loading_screen_sees_something() {
    // Without that no picture is drawn, and the place that is being loaded is given up.
    let Camera { left_edge, right_edge, bottom_edge, top_edge, .. } = anywhere();
    assert!(right_edge > left_edge && top_edge > bottom_edge);
}
