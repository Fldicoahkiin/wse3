//! The device layer: resources, pipelines and passes, without knowledge of what is drawn.

#[cfg(windows)]
mod d3d11;
mod vulkan;

use crate::{Error, Result, shader::Shader};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    Vulkan,
    Direct3d11,
}

/// Which graphics card to use.
#[derive(Clone, Debug, Default)]
pub enum AdapterChoice {
    /// The first discrete card, or else the first of any kind.
    #[default]
    Default,
    /// The first whose name contains this text, ignoring case.
    Named(String),
    /// The one Windows gives this locally unique identifier.
    Luid(u64),
    /// Microsoft's software rasteriser. Direct3D 11 only.
    Software,
}

/// Keeps the shaders that Direct3D 11 compiles in this folder from now on, and takes them from there. The first folder
/// that a program names counts. Drivers for Vulkan keep theirs by themselves.
pub fn keep_shaders_in(folder: PathBuf) {
    #[cfg(windows)]
    d3d11::keep_shaders_in(folder);
    #[cfg(not(windows))]
    drop(folder);
}

#[derive(Clone, Debug)]
pub struct DeviceOptions {
    pub api: Api,
    pub adapter: AdapterChoice,
    /// Turn on the API's validation when its layer is installed.
    pub validation: bool,
    /// Samples taken along the longer axis of a stretched texture, from 1 to 16.
    pub anisotropy: u8,
    /// The same frame is the same picture from the first one on, even if the driver sees the shaders
    /// for the first time. Without it, Direct3D 11 drivers draw with a shader while they still work on
    /// a better one, which may round the last bit of a pixel another way. Takes the calling thread
    /// about 1.4 times as long. Vulkan is always like that, for nothing.
    pub steady: bool,
}

impl Default for DeviceOptions {
    fn default() -> Self {
        Self {
            api: Api::Vulkan,
            adapter: AdapterChoice::Default,
            validation: false,
            anisotropy: 16,
            steady: false,
        }
    }
}

/// What the device offers beyond the common base. Effects ask for these, never for the API.
#[derive(Clone, Copy, Debug, Default)]
pub struct Capabilities {
    pub ray_query: bool,
    pub mesh_shader: bool,
    pub draw_indirect_count: bool,
}

#[derive(Clone, Debug)]
pub struct Adapter {
    pub api: Api,
    pub name: String,
    /// Vulkan version or Direct3D feature level.
    pub version: String,
    pub driver: String,
    pub luid: Option<u64>,
    pub validation: bool,
    pub capabilities: Capabilities,
}

macro_rules! handles {
    ($($name:ident)*) => {$(
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub(crate) struct $name(pub u32);
    )*};
}
handles!(Buffer Texture Pipeline Bindings Screen);

/// A window to show targets in.
pub(crate) struct ScreenDesc {
    pub window: RawWindowHandle,
    pub display: RawDisplayHandle,
    pub size: [u32; 2],
    /// Each picture stays for at least one refresh of the screen.
    pub synced: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BufferKind {
    Vertex,
    Index,
    Uniform,
    Storage,
    /// Written by compute shaders, and read by others or as a stream of instances.
    Work,
    /// Written by compute shaders, and read as the numbers of draws.
    Arguments,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Format {
    R8,
    Rg8,
    Rgba8,
    Rgba8Srgb,
    Bgra8,
    Rgb10a2,
    Rg11b10Float,
    R16Float,
    Rg16Float,
    Rgba16Float,
    R32Float,
    Depth32Float,
    Bc1,
    Bc1Srgb,
    Bc2,
    Bc2Srgb,
    Bc3,
    Bc3Srgb,
    Bc5,
    Bc7,
    Bc7Srgb,
}

impl Format {
    /// Edge of a block in pixels, and its size in bytes.
    pub fn block(self) -> (u32, u32) {
        match self {
            Self::R8 => (1, 1),
            Self::Rg8 | Self::R16Float => (1, 2),
            Self::Rgba8
            | Self::Rgba8Srgb
            | Self::Bgra8
            | Self::Rgb10a2
            | Self::Rg11b10Float
            | Self::Rg16Float
            | Self::R32Float
            | Self::Depth32Float => (1, 4),
            Self::Rgba16Float => (1, 8),
            Self::Bc1 | Self::Bc1Srgb => (4, 8),
            Self::Bc2 | Self::Bc2Srgb | Self::Bc3 | Self::Bc3Srgb => (4, 16),
            Self::Bc5 | Self::Bc7 | Self::Bc7Srgb => (4, 16),
        }
    }

    /// Bytes per row of blocks and number of rows.
    pub fn rows(self, width: u32, height: u32) -> (u32, u32) {
        let (edge, bytes) = self.block();
        (width.div_ceil(edge) * bytes, height.div_ceil(edge))
    }
}

pub(crate) struct TextureDesc<'a> {
    pub size: [u32; 2],
    /// Layers of an array, which only targets can be.
    pub layers: Option<u32>,
    pub format: Format,
    /// Contents per mip level, largest first. Empty for a target.
    pub levels: Vec<&'a [u8]>,
    /// Mip levels of a target. Passes draw into the first, and compute shaders write to any.
    pub mips: u32,
    /// Compute shaders may write to it.
    pub stored: bool,
    /// Usable from other devices through a handle.
    pub shared: bool,
}

impl<'a> TextureDesc<'a> {
    /// An image that passes draw into.
    pub fn target(size: [u32; 2], format: Format) -> Self {
        Self { size, layers: None, format, levels: vec![], mips: 1, stored: false, shared: false }
    }

    /// One pixel that never changes.
    pub fn texel(texel: &'a [u8; 4]) -> Self {
        Self { levels: vec![texel], ..Self::target([1, 1], Format::Rgba8) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Sampler {
    /// Trilinear or anisotropic, repeating.
    Surface,
    /// Bilinear, held at the edges.
    Image,
    /// Trilinear, held at the edges.
    Level,
    /// Bilinear, repeating sideways and held at the top and bottom.
    Panorama,
    /// Bilinear share of texels that are not nearer than the reference.
    Shadow,
}

impl Sampler {
    pub const ALL: [Self; 5] =
        [Self::Surface, Self::Image, Self::Level, Self::Panorama, Self::Shadow];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Resource {
    Buffer(Buffer),
    Texture(Texture),
    /// A mip level for a compute shader to write to.
    Level(Texture, u32),
    Sampler(Sampler),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum VertexFormat {
    Float2,
    Float3,
    Float4,
    Unorm8x4,
    Uint16x4,
    Unorm16x4,
    Uint,
}

/// One buffer of vertex data. Attributes are (location, format, offset).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stream {
    pub stride: u32,
    pub per_instance: bool,
    pub attributes: &'static [(u32, VertexFormat, u32)],
}

/// How the first colour attachment takes a pixel. The others are overwritten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Blend {
    Replace,
    Over,
    Add,
    Multiply,
}

/// Depth is 1 at the near plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Depth {
    Off,
    /// Nearer pixels are drawn and stored.
    Write,
    /// What has been drawn before for its depth alone. Nothing is stored: a graphics card can only leave out what is
    /// hidden before it works out its light if a pixel that is cut away changes no depth.
    Again,
    /// Nearer pixels are drawn.
    Test,
    /// Pixels are drawn where nothing has been stored.
    Behind,
}

pub(crate) struct PipelineDesc<'a> {
    pub shader: &'a Shader,
    pub vertex: &'static str,
    /// Without one, only depth is written.
    pub fragment: Option<&'static str>,
    pub streams: &'a [Stream],
    pub colors: &'a [Format],
    pub depth: Depth,
    pub blend: Blend,
    pub two_sided: bool,
}

/// Groups of bindings that a pipeline can have. Every Vulkan device has at least as many.
pub(crate) const GROUPS: usize = 4;

#[derive(Clone, Copy, Debug)]
pub(crate) struct DrawCall {
    pub pipeline: Pipeline,
    pub bindings: [Option<Bindings>; GROUPS],
    pub streams: [Option<Buffer>; 2],
    /// Buffer and whether its indices are 32-bit.
    pub indices: Option<(Buffer, bool)>,
    /// Indices, or vertices without an index buffer.
    pub count: u32,
    pub first_instance: u32,
    pub instances: u32,
    /// Buffer and place in bytes of the numbers to draw with. A compute shader wrote them, and they
    /// are used instead of the three above.
    pub arguments: Option<(Buffer, u32)>,
}

/// One layer of a texture to draw into.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Attachment<C> {
    pub texture: Texture,
    pub layer: u32,
    /// Without a value, what earlier passes drew stays.
    pub clear: Option<C>,
}

impl<C> Attachment<C> {
    pub fn new(texture: Texture, clear: Option<C>) -> Self {
        Self { texture, layer: 0, clear }
    }
}

/// Draws into one set of attachments of the same size.
pub(crate) struct Pass<'a> {
    pub name: &'static str,
    pub colors: Vec<Attachment<[f32; 4]>>,
    pub depth: Option<Attachment<f32>>,
    pub draws: &'a [DrawCall],
}

/// Runs a compute shader. Each one sees what those before it wrote.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dispatch {
    pub pipeline: Pipeline,
    pub bindings: Bindings,
    /// Workgroups across and down.
    pub groups: [u32; 2],
}

pub(crate) enum Work<'a> {
    Draw(Pass<'a>),
    Compute { name: &'static str, dispatches: &'a [Dispatch] },
}

/// Words that a frame can report from the graphics card.
pub(crate) const REPORT: usize = 8;

impl Work<'_> {
    fn name(&self) -> &'static str {
        match self {
            Self::Draw(pass) => pass.name,
            Self::Compute { name, .. } => name,
        }
    }
}

/// Spans in one submission that are timed. Passes of the same name that follow each other are one. A frame of
/// the engine's own has no more than 25, and each step of a chain adds one.
pub(crate) const MAX_SPANS: usize = 128;

/// For each piece of work whether a span begins with it, and whether one ends.
pub(crate) fn spans<'w>(work: &'w [Work]) -> impl Iterator<Item = [bool; 2]> + 'w {
    let differs = |a: usize, b: usize| match (work.get(a), work.get(b)) {
        (Some(a), Some(b)) => a.name() != b.name(),
        _ => true,
    };
    (0..work.len()).map(move |n| [n == 0 || differs(n - 1, n), differs(n, n + 1)])
}

/// What the checks of a pass need to know about a target.
pub(crate) trait Targets {
    /// Targets that shaders read through a group of bindings.
    fn bound(&self, bindings: Bindings) -> &[Texture];
    /// Targets that compute shaders write to through it.
    fn written(&self, bindings: Bindings) -> &[Texture];
    fn drawn(&self, texture: Texture) -> bool;
}

/// What the draws of a pass read from. Most draws read from the same as the one before, and that is left out.
pub(crate) fn bindings_of(pass: &Pass) -> impl Iterator<Item = Bindings> {
    let mut before = None;
    let changes = pass.draws.iter().flat_map(move |draw| {
        let before = before.replace(draw.bindings).unwrap_or_default();
        draw.bindings
            .into_iter()
            .zip(before)
            .filter(|(own, before)| own != before)
            .map(|(own, _)| own)
    });
    changes.flatten()
}

/// Rejects a pass that would read what it draws into, or what nothing has been drawn into yet.
/// The APIs leave the result of either undefined.
pub(crate) fn check_pass(pass: &Pass, targets: &impl Targets) -> Result<()> {
    let error = |what: &str| Err(Error::Invalid(format!("pass {} {what}", pass.name)));
    let depth = pass.depth.iter().map(|d| (d.texture, d.clear.is_none()));
    let attached: Vec<_> =
        pass.colors.iter().map(|c| (c.texture, c.clear.is_none())).chain(depth).collect();
    if attached.iter().any(|&(texture, kept)| kept && !targets.drawn(texture)) {
        return error("keeps an attachment that is empty");
    }
    for bindings in bindings_of(pass) {
        for texture in targets.bound(bindings) {
            if attached.iter().any(|(a, _)| a == texture) {
                return error("reads its own attachment");
            }
            if !targets.drawn(*texture) {
                return error("reads a target that is empty");
            }
        }
    }
    Ok(())
}

/// Rejects compute shaders that would read what nothing has been drawn into yet, or what is written to in the
/// same pass.
pub(crate) fn check_dispatches(
    name: &str,
    dispatches: &[Dispatch],
    targets: &impl Targets,
) -> Result<()> {
    let bound = || dispatches.iter().flat_map(|d| targets.bound(d.bindings));
    if bound().any(|&texture| !targets.drawn(texture)) {
        return Err(Error::Invalid(format!("pass {name} reads a target that is empty")));
    }
    let mut written = dispatches.iter().flat_map(|d| targets.written(d.bindings));
    match written.any(|texture| bound().any(|read| read == texture)) {
        true => Err(Error::Invalid(format!("pass {name} reads a target that it writes to"))),
        false => Ok(()),
    }
}

/// What has become of a picture that was to be seen in a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Yes,
    /// The window cannot take it yet. It is to be given again.
    Later,
    /// Nobody can see the window now, and nothing waits for the screen.
    Hidden,
}

/// Frames submitted and not yet known to be finished.
pub(crate) const FRAMES: usize = 2;

/// One thread at a time has it.
pub(crate) trait Device: Send {
    fn adapter(&self) -> &Adapter;

    /// A buffer with `dynamic` set is written through `write_buffer`, up to once a frame.
    fn create_buffer(
        &mut self,
        kind: BufferKind,
        size: u64,
        data: &[u8],
        dynamic: bool,
    ) -> Result<Buffer>;
    /// Replaces the contents of a dynamic buffer from the next submission on.
    fn write_buffer(&mut self, buffer: Buffer, data: &[u8]) -> Result<()>;
    /// Replaces the beginning of a buffer that is not dynamic from the next submission on. It is copied to where the
    /// graphics card has it at hand, which pays for what shaders read more than once or in any order.
    fn send_buffer(&mut self, buffer: Buffer, data: &[u8]) -> Result<()>;
    fn create_texture(&mut self, desc: &TextureDesc) -> Result<Texture>;
    fn open_shared_texture(&mut self, handle: u64) -> Result<(Texture, [u32; 2], Format)>;
    fn shared_handle(&self, texture: Texture) -> Result<u64>;
    fn create_pipeline(&mut self, desc: &PipelineDesc) -> Result<Pipeline>;
    fn create_compute(&mut self, shader: &Shader, entry: &'static str) -> Result<Pipeline>;
    /// `resources` follow the order of the bindings in the group. Pipelines whose group has the
    /// same bindings can share them.
    fn create_bindings(
        &mut self,
        pipeline: Pipeline,
        group: usize,
        resources: &[Resource],
    ) -> Result<Bindings>;

    fn destroy_buffer(&mut self, buffer: Buffer);
    fn destroy_texture(&mut self, texture: Texture);
    fn destroy_bindings(&mut self, bindings: Bindings);
    fn destroy_pipeline(&mut self, pipeline: Pipeline);

    /// Waits until the frame before the last has finished, and frees what it used.
    fn begin(&mut self) -> Result<()>;
    /// `report` is a buffer whose first `REPORT` words `reported` gives once the work is done.
    /// Whether `begin` would have to wait now.
    fn is_behind(&self) -> Result<bool>;
    fn submit(&mut self, work: &[Work], report: Option<Buffer>) -> Result<()>;
    fn wait(&mut self) -> Result<()>;
    fn create_screen(&mut self, desc: &ScreenDesc) -> Result<Screen>;
    /// Copies a target into a window, after everything that has been submitted.
    /// With `waits`, it is never too early.
    fn show(&mut self, screen: Screen, texture: Texture, waits: bool) -> Result<Shown>;
    /// Whether pictures wait for the screen from now on.
    fn set_synced(&mut self, screen: Screen, synced: bool) -> Result<()>;
    fn destroy_screen(&mut self, screen: Screen);
    /// Tightly packed rows of the first mip level and layer.
    fn read_texture(&mut self, texture: Texture) -> Result<Vec<u8>>;
    /// Milliseconds that the graphics card spent on each span of passes of the latest submission known to
    /// have finished. Empty if the card cannot tell.
    fn timings(&self) -> &[(&'static str, f32)];
    /// What the latest submission known to have finished has reported.
    fn reported(&self) -> Option<[u32; REPORT]>;
    /// Validation messages since the last call.
    fn messages(&mut self) -> Vec<String>;
}

#[cfg(windows)]
pub(crate) use d3d11::compile;

pub(crate) fn open(options: &DeviceOptions) -> Result<Box<dyn Device>> {
    match options.api {
        Api::Vulkan => Ok(Box::new(vulkan::Vulkan::new(options)?)),
        #[cfg(windows)]
        Api::Direct3d11 => Ok(Box::new(d3d11::Direct3d11::new(options)?)),
        #[cfg(not(windows))]
        Api::Direct3d11 => Err(Error::Unsupported("Direct3D 11 needs Windows".into())),
    }
}

/// Names of the graphics cards an API can use.
pub fn adapters(api: Api) -> Result<Vec<String>> {
    match api {
        Api::Vulkan => vulkan::adapters(),
        #[cfg(windows)]
        Api::Direct3d11 => d3d11::adapters(),
        #[cfg(not(windows))]
        Api::Direct3d11 => Err(Error::Unsupported("Direct3D 11 needs Windows".into())),
    }
}

/// A name that stays, for passes that somebody else has named. There are never more of them than people think of, and
/// a program that makes them up gets one name for all from some number on.
pub(crate) fn lasting(name: &str) -> &'static str {
    use std::{collections::BTreeSet, sync::Mutex};
    const MOST: usize = 4096;
    static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut names = NAMES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(known) = names.get(name) {
        return known;
    }
    if names.len() >= MOST {
        return "step";
    }
    let name: &'static str = Box::leak(name.into());
    names.insert(name);
    name
}

/// Values addressed by handles. A handle is an index and the generation of its place, so one that
/// outlives its value finds nothing instead of the next value put there. Generations start at 1,
/// so 0 is never a handle.
pub(crate) struct Slots<T> {
    items: Vec<(u32, Option<T>)>,
    free: Vec<u32>,
}

const INDEX_BITS: u32 = 20;

impl<T> Default for Slots<T> {
    fn default() -> Self {
        Self { items: vec![], free: vec![] }
    }
}

impl<T> Slots<T> {
    pub fn insert(&mut self, item: T) -> u32 {
        let index = self.free.pop().unwrap_or_else(|| {
            self.items.push((1, None));
            self.items.len() as u32 - 1
        });
        let (generation, place) = &mut self.items[index as usize];
        *place = Some(item);
        *generation << INDEX_BITS | index
    }

    fn place(&self, handle: u32) -> Option<usize> {
        let index = (handle & ((1 << INDEX_BITS) - 1)) as usize;
        let generation = self.items.get(index)?.0;
        (generation == handle >> INDEX_BITS).then_some(index)
    }

    pub fn get(&self, handle: u32) -> Option<&T> {
        self.items[self.place(handle)?].1.as_ref()
    }

    pub fn get_mut(&mut self, handle: u32) -> Option<&mut T> {
        let index = self.place(handle)?;
        self.items[index].1.as_mut()
    }

    pub fn remove(&mut self, handle: u32) -> Option<T> {
        let index = self.place(handle)?;
        let (generation, place) = &mut self.items[index];
        let item = place.take()?;
        *generation = ((*generation + 1) & (u32::MAX >> INDEX_BITS)).max(1);
        self.free.push(index as u32);
        Some(item)
    }

    /// Everything that is there, with its handles.
    pub fn entries(&self) -> impl DoubleEndedIterator<Item = (u32, &T)> {
        self.items.iter().enumerate().filter_map(|(index, (generation, item))| {
            Some((*generation << INDEX_BITS | index as u32, item.as_ref()?))
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter().filter_map(|(_, item)| item.as_ref())
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.items.iter_mut().filter_map(|(_, item)| item.as_mut())
    }

    pub fn drain(&mut self) -> impl Iterator<Item = T> {
        self.free.clear();
        std::mem::take(&mut self.items).into_iter().filter_map(|(_, item)| item)
    }
}

#[test]
fn a_handle_does_not_find_the_next_value_in_its_place() {
    let mut slots = Slots::default();
    let first = slots.insert("first");
    slots.remove(first);
    let second = slots.insert("second");
    assert_eq!(slots.get(first), None);
    assert_eq!(slots.remove(first), None);
    assert_eq!(slots.get(second), Some(&"second"));
}
