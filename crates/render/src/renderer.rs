//! Resources by handle, and the steps from a `Frame` to an image.

use crate::{
    Adapter, Affine, Alpha, BodyValues, Camera, Cascade, Cover, DeviceOptions, Draw, EVERY_LIGHT,
    Effects, Error, Finish, Frame, Indices, JointRange, Layer, Light, LightKind, Material,
    MaterialId, MeshData, MeshId, Metal, PixelFormat, Previous, Result, Shades, Shadows,
    SunMapDesc, SunMapId, SurfaceCode, SurfaceId, TargetDesc, TargetFormat, TargetId, Technique,
    TechniqueCode, TechniqueId, TextureId, TextureSource, TextureUse, TransparentOrder, Vertex,
    Visuals, VisualsCode, VisualsId,
    bounds::{Bounds, MeshBounds, Planes},
    cascades,
    crowd::{Crowd, CrowdPart, Instances, Lane, MemberId},
    cull::{self, Culled, Culling, Round, Tiles},
    dds::{self, Image as Pixels},
    gpu::{
        self, Attachment, Bindings, Blend, Buffer, BufferKind, Depth, Device, DrawCall, Format,
        GROUPS, Pipeline, PipelineDesc, Resource, Sampler, Screen, ScreenDesc, Shown, Slots,
        Stream, Texture, TextureDesc, VertexFormat, Work,
    },
    lamps::{self, Lamps},
    light_axes,
    picture::{
        self, Groups, Image, Route, SceneImages, ScreenPipelines, Step, Steps, Target,
        screen_pipeline, whole_screen,
    },
    shader::Shader,
    shades::{Pictures, Room},
    sheet::{Piece, Run, Sheet, SheetId, Sheets},
    strokes::{Stroke, Strokes, low_fog},
    surface::Job,
    versions::{Version, Versions, compile},
    visuals::{self, Made, Runner, ViewConstants, VisualsEntry},
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use naga::ShaderStage;
use openwarband_visuals::Place;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use rayon::prelude::*;
use std::{
    ops::Range,
    time::{Duration, Instant},
};

/// A window that targets are shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScreenId(u32);

/// Marks an instance without joints in the shaders, and one that somebody wears or holds.
const RIGID: u32 = u32::MAX;
const ON_SOMEBODY: u32 = u32::MAX - 1;
/// Most cascades of a light.
const CASCADES: usize = 4;
/// Roughness of the layers of a sky's light. One more layer holds the irradiance.
const SKY_ROUGHNESS: [f32; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
const SKY_SIZE: [u32; 2] = [256, 128];

/// What the shaders of the scene and of shadow maps begin with.
pub(crate) const MESH: &str = include_str!("shaders/mesh.wgsl");
/// Source of the scene pass, behind the part about meshes.
pub(crate) const SCENE: &str =
    concat!(include_str!("shaders/scene.wgsl"), include_str!("shaders/physical.wgsl"));
/// The same without a technique.
pub(crate) const BARE_SCENE: &str = include_str!("shaders/scene.wgsl");
/// The same of the passes for shadow maps.
pub(crate) const SHADOW: &str = include_str!("shaders/shadow.wgsl");

/// `Vertex` with weights in 16 bits.
/// Joints that a vertex can name with 16 bits.
const MOST_JOINTS: u32 = 1 << 16;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PackedVertex {
    position: [f32; 3],
    normal: [f32; 3],
    tangent: [f32; 4],
    uv: [f32; 2],
    color: [u8; 4],
    joints: [u16; 4],
    weights: [u16; 4],
}

const STREAMS: [Stream; 2] = [
    Stream {
        stride: size_of::<PackedVertex>() as u32,
        per_instance: false,
        attributes: &[
            (0, VertexFormat::Float3, 0),
            (1, VertexFormat::Float3, 12),
            (2, VertexFormat::Float4, 24),
            (3, VertexFormat::Float2, 40),
            (4, VertexFormat::Unorm8x4, 48),
            (5, VertexFormat::Uint16x4, 52),
            (6, VertexFormat::Unorm16x4, 60),
        ],
    },
    Stream { stride: 4, per_instance: true, attributes: &[(7, VertexFormat::Uint, 0)] },
];

/// `Frame` of `scene.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameConstants {
    view_projection: [[f32; 4]; 4],
    steady: [[f32; 4]; 4],
    steady_before: [[f32; 4]; 4],
    cascades: [[[f32; 4]; 4]; CASCADES],
    cascade_ends: [f32; 4],
    cascade_texels: [f32; 4],
    eye: [f32; 4],
    forward: [f32; 4],
    corner: [f32; 4],
    across: [f32; 4],
    down: [f32; 4],
    sky: [f32; 4],
    ground: [f32; 4],
    sky_strength: [f32; 4],
    sky_radiance: [f32; 4],
    fog: [f32; 4],
    counts: [f32; 4],
    switches: [f32; 4],
    numbers: [f32; 4],
    mirror: [[f32; 4]; 4],
    depth: [f32; 4],
    low_fog: [f32; 4],
    swell: [f32; 4],
    kept: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    place: Affine,
    color: [f32; 4],
    uv_offset: [f32; 2],
    first_joint: u32,
    light: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightConstants {
    place: [f32; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaterialConstants {
    color: [f32; 4],
    reflectance: [f32; 4],
    options: [f32; 4],
    limits: [f32; 4],
    cover: [[f32; 4]; 3],
    cover_options: [f32; 4],
    cover_place: [f32; 4],
    metal: [f32; 4],
    finish: [f32; 4],
    emission: [f32; 4],
    gloss: [f32; 4],
}

struct Mesh {
    vertices: Buffer,
    indices: Buffer,
    wide: bool,
    index_count: u32,
    vertex_count: usize,
    dynamic: bool,
    /// Joints a draw has to supply: one more than the highest index used.
    joints: u32,
    bounds: MeshBounds,
}

struct TextureEntry {
    texture: Texture,
    materials: u32,
    /// Destroyed by the caller, and waiting for its last material.
    released: bool,
}

struct MaterialEntry {
    alpha: Alpha,
    two_sided: bool,
    casts_shadow: bool,
    constants: Buffer,
    bindings: Bindings,
    textures: [Option<TextureId>; 12],
    pipelines: MaterialPipelines,
    /// Those of frames with visuals, once there has been one.
    lit: Option<LitPipelines>,
    /// How it is drawn then.
    lit_ways: LitWays,
    surface: Option<SurfaceId>,
    technique: Option<TechniqueId>,
    /// Drawn after the rest.
    after: bool,
    /// Metres that its corners may move.
    reach: f32,
}

/// What draws the surfaces of a material.
#[derive(Clone, Copy)]
struct MaterialPipelines {
    /// Colour alone, and with layers.
    main: [Pipeline; 2],
    /// Goes over the same surfaces again, for edges that hide nothing.
    edges: Option<Pipeline>,
    /// Depth for a light, and the picture for the shadow of somebody.
    shadow: Pipeline,
    picture: Pipeline,
}

/// What draws the surfaces of a material in frames with visuals.
#[derive(Clone, Copy)]
struct LitPipelines {
    /// Depth, normals and motion, for what covers what is behind it.
    facts: Option<Pipeline>,
    main: Pipeline,
    edges: Option<Pipeline>,
}

/// The same before anybody has made them.
#[derive(Clone, Copy)]
struct LitWays {
    facts: Option<Way>,
    main: Way,
    edges: Option<Way>,
}

/// Images that a pipeline draws into, next to depth.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fills {
    /// None, for shadow maps.
    Nothing,
    /// Where something is, for pictures of people.
    Covered,
    Color,
    Layers,
    Facts,
}

/// What a pipeline does with the surfaces that it draws. The rest is the same for all.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Way {
    version: Version,
    fragment: Option<&'static str>,
    fills: Fills,
    depth: Depth,
    blend: Blend,
    two_sided: bool,
}

/// Whose shaders a material has.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    Engine,
    Surface(SurfaceId),
    Technique(TechniqueId),
}

/// A function that an author wrote, with the pipelines of the materials that have it.
struct SurfaceEntry {
    code: SurfaceCode,
    pipelines: Vec<(Way, Pipeline)>,
    /// Values of bodies that say nothing.
    start: Vec<[f32; 4]>,
    materials: u32,
    /// Destroyed by the caller, and waiting for its last material.
    released: bool,
}

/// Rules for light that a program has brought along, with the pipelines of the materials that have them.
struct TechniqueEntry {
    code: TechniqueCode,
    pipelines: Vec<(Way, Pipeline)>,
    materials: u32,
    released: bool,
}

/// Pipelines that draw meshes and the sky.
struct ScenePipelines {
    /// The scene shader of materials without a function of an author.
    versions: Versions,
    /// Those of materials without a function of an author.
    ways: Vec<(Way, Pipeline)>,
    backdrop: [Pipeline; 2],
    /// The sky among depth, normals and motion, once there has been a frame with visuals.
    backdrop_facts: Option<Pipeline>,
    sky_shrink: Pipeline,
    sky_blur: Pipeline,
    sky_irradiance: Pipeline,
}

/// Buffers holding the contents of one frame, as long as the largest frame so far.
struct FrameBuffers {
    constants: Buffer,
    /// Those of the picture in the mirror.
    mirror: Buffer,
    instances: Buffer,
    joints: Buffer,
    lights: Buffer,
    places_before: Buffer,
    joints_before: Buffer,
    /// Where the values of each instance begin, and the values.
    value_places: Buffer,
    values: Buffer,
    /// World to clip space of each cascade.
    cascades: [Buffer; CASCADES],
    /// The instances that each pass draws, one list after another. It is the per-instance stream
    /// that tells the shader its instance.
    order: Buffer,
    capacity: Capacity,
}

/// Lengths of the frame's lists.
#[derive(Clone, Copy, PartialEq)]
struct Capacity {
    instances: usize,
    joints: usize,
    lights: usize,
    order: usize,
    values: usize,
}

/// What the sun sees of a scene, in the one layer of an image.
struct SunMap {
    texture: Texture,
    cascade: Cascade,
    shadows: Shadows,
}

/// The light of a sky map, blurred for each roughness.
struct Sky {
    id: TextureId,
    light: Texture,
    /// The map at the size of `light`, which everything else is made from.
    small: Texture,
    settings: Vec<Buffer>,
    ready: bool,
}

/// The bit of what the mirror shows.
const IN_MIRROR: u64 = 1 << (CASCADES + 1);
/// The first bit of the maps of lamps.
const LAMP_BITS: usize = CASCADES + 2;
const _: () = assert!(LAMP_BITS + lamps::LAYERS <= 64);

/// An instance and the passes that see it.
#[derive(Clone, Copy)]
struct Placed {
    mesh: MeshId,
    material: MaterialId,
    /// Bit 0 for the camera, bit 1 and up for the cascades, [`IN_MIRROR`], and one for each map of a lamp.
    seen: u64,
    /// It never moves.
    still: bool,
}

#[derive(Clone, Debug)]
pub struct PassReport {
    pub name: &'static str,
    /// Draw calls, or compute shaders.
    pub calls: usize,
    /// With occlusion culling, `Renderer::culled` tells how many of the scene's were drawn.
    pub triangles: u64,
}

/// What a frame came to.
#[derive(Clone, Debug)]
pub struct Report {
    pub draws: usize,
    /// Draws that lie in the view of the camera or a light.
    pub visible: usize,
    pub joints: usize,
    pub passes: Vec<PassReport>,
    pub cascades: Vec<Cascade>,
    /// Time that `render` worked on the calling thread.
    pub cpu: Duration,
    /// Time since the frame before in which the calling thread waited for the GPU to finish the one before the last.
    pub waited: Duration,
}

pub struct Renderer {
    device: Box<dyn Device>,
    scene: ScenePipelines,
    screen: ScreenPipelines,
    meshes: Slots<Mesh>,
    textures: Slots<TextureEntry>,
    materials: Slots<MaterialEntry>,
    surfaces: Slots<SurfaceEntry>,
    techniques: Slots<TechniqueEntry>,
    targets: Slots<Target>,
    white: Texture,
    /// Stand in for shadow maps and sky light in frames without them.
    blank_shadow: Texture,
    blank_sky: Texture,
    blanks_drawn: bool,
    shadow_map: Option<(Texture, [u32; 2])>,
    sun_maps: Slots<SunMap>,
    /// Shadows of people, and the sheet for those that are far away in the frame that is being drawn.
    pictures: Pictures,
    shade_sheet: Option<Texture>,
    skies: Vec<Sky>,
    buffers: FrameBuffers,
    groups: Groups,
    culling: Culling,
    /// People whom others move, once there are any.
    crowd: Option<Crowd>,
    /// This graphics card could not be made to draw any.
    has_no_crowd: bool,
    strokes: Strokes,
    sheet: Sheets,
    sheets: Slots<Sheet>,
    lamps: Lamps,
    visuals: Slots<VisualsEntry>,
    /// What steps and lit surfaces want to know about a frame.
    view: Buffer,
    masks: Buffer,
    /// Some material has no pipelines for frames with visuals.
    unlit: bool,
    // Kept between frames for their memory.
    sorted: Vec<(SortKey, u32)>,
    instances: Vec<Instance>,
    places_before: Vec<Affine>,
    value_places: Vec<u32>,
    values: Vec<[f32; 4]>,
    /// Joints of the frame with those of the pictures of people behind them.
    joints: Vec<Affine>,
    placed: Vec<Placed>,
    /// See [`Report::waited`].
    waited: Duration,
    order: Vec<u32>,
    steps: Steps,
}

impl Placed {
    /// Maps of lamps that show it.
    fn by_lamps(&self) -> usize {
        (self.seen >> LAMP_BITS).count_ones() as usize
    }
}

/// Gets the device ready for the next frame, which waits for the GPU if that is two frames behind.
fn begin(device: &mut dyn Device, waited: &mut Duration) -> Result<()> {
    let start = Instant::now();
    device.begin()?;
    *waited += start.elapsed();
    Ok(())
}

/// Where a draw comes in the order of a frame, and, if its mesh is there, the box around it and the passes that see it,
/// see [`Placed::seen`].
type Found = (SortKey, Option<(Bounds, u64)>);

/// As many draws as one core looks at at least. Fewer are done sooner than another one is woken up.
const DRAWS_FOR_A_CORE: usize = 512;

/// Opaque draws group by state, material and mesh. Transparent ones come last, and the far ones first.
type SortKey = (u64, u64);

/// What goes over a scene.
#[derive(Clone, Copy, Debug, Default)]
pub struct Over<'a> {
    /// In their order, over the scene itself.
    pub strokes: &'a [Stroke<'a>],
    /// In their order, over the finished picture.
    pub sheets: &'a [SheetId],
}

fn missing(what: &str, handle: u32) -> Error {
    Error::Invalid(format!("{what} {handle:#x} does not exist"))
}

/// The image of a texture that nobody has destroyed.
fn usable(textures: &Slots<TextureEntry>, id: TextureId) -> Result<Texture> {
    let entry = textures.get(id.0).filter(|entry| !entry.released);
    Ok(entry.ok_or_else(|| missing("texture", id.0))?.texture)
}

fn pack(vertex: &Vertex) -> PackedVertex {
    let sum: f32 = vertex.weights.iter().sum();
    let mut weights = [0; 4];
    if sum > 0.0 {
        weights = vertex.weights.map(|w| (w / sum * 65535.0).round() as u16);
        // Rounding may miss the total by a little. The largest weight takes the difference, so
        // that the blended transform stays affine.
        let total: i32 = weights.iter().map(|&w| i32::from(w)).sum();
        let largest = (0..4).max_by_key(|&i| weights[i]).unwrap_or(0);
        weights[largest] = (i32::from(weights[largest]) + 65535 - total) as u16;
    }
    PackedVertex {
        position: vertex.position,
        normal: vertex.normal,
        tangent: vertex.tangent,
        uv: vertex.uv,
        color: vertex.color,
        joints: vertex.joints,
        weights,
    }
}

/// Checks vertices, and returns them packed with the number of joints they need.
fn pack_all(vertices: &[Vertex]) -> Result<(Vec<PackedVertex>, u32)> {
    let mut joints = 0;
    let mut packed = Vec::with_capacity(vertices.len());
    for (i, vertex) in vertices.iter().enumerate() {
        if !vertex.weights.iter().all(|w| (0.0..=f32::MAX).contains(w)) {
            return Err(Error::Invalid(format!("weights of vertex {i}")));
        }
        for (&joint, &weight) in vertex.joints.iter().zip(&vertex.weights) {
            if weight > 0.0 {
                joints = joints.max(u32::from(joint) + 1);
            }
        }
        let mut vertex = pack(vertex);
        for (joint, weight) in vertex.joints.iter_mut().zip(vertex.weights) {
            if weight == 0 {
                *joint = 0;
            }
        }
        packed.push(vertex);
    }
    Ok((packed, joints))
}

const LAYERS: [Format; 4] =
    [Format::Rgba16Float, Format::Rgba16Float, Image::Normal.format(), Image::Motion.format()];
const FACTS: [Format; 3] = [Image::Normal.format(), Image::Motion.format(), Image::Metres.format()];

impl Way {
    /// Every way that a material without a function of an author can ask for.
    fn all() -> impl Iterator<Item = Self> {
        let (color, version) = (Fills::Color, Version::Plain);
        let kinds = [
            (Some("plain"), color, Depth::Write, Blend::Replace),
            (Some("layered"), Fills::Layers, Depth::Write, Blend::Replace),
            (Some("plain"), color, Depth::Test, Blend::Over),
            (Some("thick"), color, Depth::Write, Blend::Over),
            (Some("thin"), color, Depth::Test, Blend::Over),
            (Some("mixed"), color, Depth::Test, Blend::Add),
            (Some("mixed"), color, Depth::Write, Blend::Add),
            (Some("mixed"), color, Depth::Test, Blend::Multiply),
            (Some("mixed"), color, Depth::Write, Blend::Multiply),
        ];
        let kinds = kinds.into_iter().flat_map(move |(fragment, fills, depth, blend)| {
            [false, true].map(|two_sided| Self {
                version,
                fragment,
                fills,
                depth,
                blend,
                two_sided,
            })
        });
        let light = [false, true].map(|masked| [Self::picture(masked), Self::shadow(masked)]);
        kinds.chain(light.into_iter().flatten())
    }

    /// Clothes are open surfaces. Seen from inside they still keep light out.
    fn shadow(masked: bool) -> Self {
        let fragment = masked.then_some("masked");
        let (depth, blend) = (Depth::Write, Blend::Replace);
        let version = Version::Plain;
        Self { version, fragment, fills: Fills::Nothing, depth, blend, two_sided: true }
    }

    /// The same without depth.
    fn picture(masked: bool) -> Self {
        let fragment = Some(if masked { "covered_masked" } else { "covered" });
        Self { fragment, fills: Fills::Covered, depth: Depth::Off, ..Self::shadow(masked) }
    }

    /// It sees things as the light does.
    fn is_shadow(&self) -> bool {
        matches!(self.fills, Fills::Nothing | Fills::Covered)
    }

    /// `shader` is of the version that it wants, or for shadow maps.
    fn pipeline(&self, device: &mut dyn Device, shader: &Shader) -> Result<Pipeline> {
        let colors: &[Format] = match self.fills {
            Fills::Nothing => &[],
            Fills::Covered => &[Format::R8],
            Fills::Color => &LAYERS[..1],
            Fills::Layers => &LAYERS,
            Fills::Facts => &FACTS,
        };
        device.create_pipeline(&PipelineDesc {
            shader,
            vertex: "vertex",
            fragment: self.fragment,
            streams: &STREAMS,
            colors,
            depth: self.depth,
            blend: self.blend,
            two_sided: self.two_sided,
        })
    }
}

impl ScenePipelines {
    fn new(device: &mut dyn Device) -> Result<Self> {
        let mut versions = Versions::new("scene", SCENE.into(), None)?;
        let shadow = Shader::parse("shadow", &[MESH, SHADOW])?;
        let scene = versions.get(Version::Plain)?;
        let sky = [include_str!("shaders/screen.wgsl"), include_str!("shaders/sky.wgsl")];
        let sky = Shader::parse("sky", &sky)?;
        let hdr = Format::Rgba16Float;
        let ways = Way::all().map(|way| {
            let shader = if way.is_shadow() { &shadow } else { &*scene };
            Ok((way, way.pipeline(device, shader)?))
        });
        let ways = ways.collect::<Result<_>>()?;
        let mut backdrop = |fragment, colors: &[Format]| {
            device.create_pipeline(&PipelineDesc {
                shader: scene,
                vertex: "backdrop",
                fragment: Some(fragment),
                streams: &[],
                colors,
                depth: Depth::Behind,
                blend: Blend::Replace,
                two_sided: true,
            })
        };
        let backdrop =
            [backdrop("backdrop_plain", &[hdr])?, backdrop("backdrop_layered", &LAYERS)?];
        Ok(Self {
            versions,
            ways,
            backdrop,
            backdrop_facts: None,
            sky_shrink: screen_pipeline(device, &sky, "shrink", hdr)?,
            sky_blur: screen_pipeline(device, &sky, "blur", hdr)?,
            sky_irradiance: screen_pipeline(device, &sky, "irradiance", hdr)?,
        })
    }

    /// Any pipeline of the scene shader, for its groups of bindings.
    fn any(&self) -> Pipeline {
        self.ways[0].1
    }

    /// Any pipeline of the shader for shadow maps.
    fn any_shadow(&self) -> Pipeline {
        let shadow = self.ways.iter().rfind(|(way, _)| way.is_shadow());
        shadow.map_or(self.ways[0].1, |(_, pipeline)| *pipeline)
    }
}

/// The pipelines of a material, where `find` has or makes one.
fn pipelines_for(
    material: &Material,
    solid: bool,
    holes: bool,
    mut find: impl FnMut(Way) -> Result<Pipeline>,
) -> Result<MaterialPipelines> {
    let two_sided = material.two_sided;
    let (writes, both) = (material.writes_depth, material.alpha == Alpha::Blend);
    let depth = if writes { Depth::Write } else { Depth::Test };
    let version = Version::Plain;
    let mut way = |fragment, layered: bool, depth, blend| {
        let fills = if layered { Fills::Layers } else { Fills::Color };
        find(Way { version, fragment: Some(fragment), fills, depth, blend, two_sided })
    };
    let one = |pipeline| [pipeline; 2];
    let main = match material.alpha {
        _ if material.technique.is_some_and(|technique| technique.after) => {
            one(way("plain", false, Depth::Off, Blend::Over)?)
        }
        Alpha::Opaque | Alpha::Mask(_) => [
            way("plain", false, Depth::Write, Blend::Replace)?,
            way("layered", true, Depth::Write, Blend::Replace)?,
        ],
        Alpha::Blend if writes => one(way("thick", false, depth, Blend::Over)?),
        Alpha::Blend => one(way("plain", false, depth, Blend::Over)?),
        Alpha::Add => one(way("mixed", false, depth, Blend::Add)?),
        Alpha::Multiply => one(way("mixed", false, depth, Blend::Multiply)?),
    };
    let split = both && writes && !solid;
    let edges = split.then(|| way("thin", false, Depth::Test, Blend::Over)).transpose()?;
    let masked = holes || material.alpha != Alpha::Opaque;
    let (shadow, picture) = (find(Way::shadow(masked))?, find(Way::picture(masked))?);
    Ok(MaterialPipelines { main, edges, shadow, picture })
}

/// How a material is drawn in frames with visuals. `solid` and `holes` are those of [`pipelines_for`].
fn lit_ways(material: &Material, solid: bool, holes: bool) -> LitWays {
    let two_sided = material.two_sided;
    let way = |fragment, depth, blend| Way {
        version: Version::Lit,
        fragment: Some(fragment),
        fills: Fills::Color,
        depth,
        blend,
        two_sided,
    };
    let depth = if material.writes_depth { Depth::Write } else { Depth::Test };
    let after = material.technique.is_some_and(|technique| technique.after);
    let covers = matches!(material.alpha, Alpha::Opaque | Alpha::Mask(_)) && !after;
    let main = match material.alpha {
        _ if after => way("plain", Depth::Off, Blend::Over),
        Alpha::Opaque | Alpha::Mask(_) => way("plain", Depth::Again, Blend::Replace),
        Alpha::Blend if material.writes_depth => way("thick", depth, Blend::Over),
        Alpha::Blend => way("plain", depth, Blend::Over),
        Alpha::Add => way("mixed", depth, Blend::Add),
        Alpha::Multiply => way("mixed", depth, Blend::Multiply),
    };
    let split = material.alpha == Alpha::Blend && material.writes_depth && !solid;
    let whole = material.alpha == Alpha::Opaque && !holes;
    let facts = covers.then_some(Way {
        version: Version::Facts,
        fragment: Some(if whole { "facts" } else { "facts_masked" }),
        fills: Fills::Facts,
        depth: Depth::Write,
        blend: Blend::Replace,
        two_sided,
    });
    LitWays { facts, main, edges: split.then(|| way("thin", Depth::Test, Blend::Over)) }
}

impl FrameBuffers {
    fn new(device: &mut dyn Device, capacity: Capacity) -> Result<Self> {
        let mut make = |kind, count: usize, size: usize| {
            device.create_buffer(kind, (count * size) as u64, &[], true)
        };
        let (affine, matrix) = (size_of::<Affine>(), size_of::<Mat4>());
        let mut cascade = || make(BufferKind::Uniform, 1, matrix);
        let cascades = [cascade()?, cascade()?, cascade()?, cascade()?];
        Ok(Self {
            constants: make(BufferKind::Uniform, 1, size_of::<FrameConstants>())?,
            mirror: make(BufferKind::Uniform, 1, size_of::<FrameConstants>())?,
            instances: make(BufferKind::Storage, capacity.instances, size_of::<Instance>())?,
            joints: make(BufferKind::Storage, capacity.joints, affine)?,
            lights: make(BufferKind::Storage, capacity.lights, size_of::<LightConstants>())?,
            places_before: make(BufferKind::Storage, capacity.instances, affine)?,
            joints_before: make(BufferKind::Storage, capacity.joints, affine)?,
            value_places: make(BufferKind::Storage, capacity.instances, size_of::<u32>())?,
            values: make(BufferKind::Storage, capacity.values, size_of::<[f32; 4]>())?,
            cascades,
            order: make(BufferKind::Vertex, capacity.order, size_of::<u32>())?,
            capacity,
        })
    }

    fn destroy(self, device: &mut dyn Device) {
        let single = [
            self.constants,
            self.mirror,
            self.instances,
            self.joints,
            self.lights,
            self.places_before,
            self.joints_before,
            self.value_places,
            self.values,
            self.order,
        ];
        for buffer in single.into_iter().chain(self.cascades) {
            device.destroy_buffer(buffer);
        }
    }
}

impl MaterialEntry {
    /// Everything that frames with visuals draw it by.
    fn ways(&self) -> impl Iterator<Item = Way> + use<> {
        let LitWays { facts, main, edges } = self.lit_ways;
        [facts, Some(main), edges].into_iter().flatten()
    }

    /// The camera sees it, and it hides what is behind it.
    fn covers(&self, placed: &Placed) -> bool {
        placed.seen & 1 != 0 && !self.alpha.transparent() && !self.after
    }

    /// Draws of the same state can follow each other without a change of the pipeline.
    fn state(&self) -> u32 {
        u32::from(matches!(self.alpha, Alpha::Mask(_))) * 2 + u32::from(self.two_sided)
    }

    /// Whose shader is wanted for that.
    fn source(&self, way: Way) -> Source {
        match (self.surface, self.technique) {
            (Some(id), _) => Source::Surface(id),
            // Without holes, where a surface lies is up to nobody.
            (None, Some(id)) if way.fragment != Some("facts") => Source::Technique(id),
            _ => Source::Engine,
        }
    }
}

impl Capacity {
    /// At least as long as needed. Growing by doubling keeps new buffers rare.
    fn grown(self, needed: Self) -> Self {
        let grow = |have: usize, need: usize| have.max(need.next_power_of_two());
        Self {
            instances: grow(self.instances, needed.instances),
            joints: grow(self.joints, needed.joints),
            lights: grow(self.lights, needed.lights),
            order: grow(self.order, needed.order),
            values: grow(self.values, needed.values),
        }
    }
}

fn four(v: [f32; 3], w: f32) -> [f32; 4] {
    [v[0], v[1], v[2], w]
}

impl Renderer {
    /// Opens the device and compiles every shader.
    pub fn new(options: &DeviceOptions) -> Result<Self> {
        let mut device = gpu::open(options)?;
        let scene = ScenePipelines::new(device.as_mut())?;
        let screen = ScreenPipelines::new(device.as_mut())?;
        let culling = Culling::new(device.as_mut())?;
        let strokes = Strokes::new(device.as_mut())?;
        let sheet = Sheets::new(device.as_mut())?;
        let lamps = Lamps::new(device.as_mut())?;
        let pictures = Pictures::new(device.as_mut())?;
        let mut uniform =
            |size: usize| device.create_buffer(BufferKind::Uniform, size as u64, &[], true);
        let (view, masks) = (uniform(size_of::<ViewConstants>())?, uniform(16)?);
        let white = device.create_texture(&TextureDesc::texel(&[255; 4]))?;
        let blank = |format| TextureDesc { layers: Some(1), ..TextureDesc::target([1, 1], format) };
        let blank_shadow = device.create_texture(&blank(Format::Depth32Float))?;
        let blank_sky = device.create_texture(&blank(Format::Rgba16Float))?;
        let capacity =
            Capacity { instances: 256, joints: 1024, lights: 16, order: 1024, values: 16 };
        let buffers = FrameBuffers::new(device.as_mut(), capacity)?;
        Ok(Self {
            device,
            scene,
            screen,
            meshes: Slots::default(),
            textures: Slots::default(),
            materials: Slots::default(),
            surfaces: Slots::default(),
            techniques: Slots::default(),
            targets: Slots::default(),
            white,
            blank_shadow,
            blank_sky,
            blanks_drawn: false,
            shadow_map: None,
            sun_maps: Slots::default(),
            pictures,
            shade_sheet: None,
            skies: vec![],
            buffers,
            groups: Groups::default(),
            culling,
            crowd: None,
            has_no_crowd: false,
            strokes,
            sheet,
            sheets: Slots::default(),
            lamps,
            visuals: Slots::default(),
            view,
            masks,
            unlit: true,
            sorted: vec![],
            instances: vec![],
            places_before: vec![],
            value_places: vec![],
            values: vec![],
            joints: vec![],
            placed: vec![],
            waited: Duration::ZERO,
            order: vec![],
            steps: Steps::default(),
        })
    }

    fn begin(&mut self) -> Result<()> {
        begin(self.device.as_mut(), &mut self.waited)
    }

    /// Makes the lists of a frame as long as this one needs them.
    fn make_room(&mut self, needed: Capacity) -> Result<()> {
        let capacity = self.buffers.capacity.grown(needed);
        if capacity != self.buffers.capacity {
            let new = FrameBuffers::new(self.device.as_mut(), capacity)?;
            self.groups.clear(self.device.as_mut());
            std::mem::replace(&mut self.buffers, new).destroy(self.device.as_mut());
        }
        Ok(())
    }

    /// Whether the next frame would have to wait for the graphics card, which is still at work on those before.
    pub fn is_behind(&self) -> Result<bool> {
        self.device.is_behind()
    }

    pub fn adapter(&self) -> &Adapter {
        self.device.adapter()
    }

    /// Messages from the API's validation layer since the last call.
    pub fn messages(&mut self) -> Vec<String> {
        self.device.messages()
    }

    /// Milliseconds that the graphics card spent on each pass of the latest frame known to have
    /// finished, which is the one before the last unless `wait` was called. Empty if the card
    /// cannot tell.
    pub fn gpu_times(&self) -> &[(&'static str, f32)] {
        self.device.timings()
    }

    /// What occlusion culling came to in the same frame, if it was on.
    pub fn culled(&self) -> Option<Culled> {
        self.device.reported().map(Culled::from)
    }

    pub fn create_mesh(&mut self, data: &MeshData) -> Result<MeshId> {
        let count = data.vertices.len();
        let (bytes, wide, index_count, highest): (&[u8], _, _, _) = match data.indices {
            Indices::U16(i) => {
                (bytemuck::cast_slice(i), false, i.len(), i.iter().max().map(|&i| i as usize))
            }
            Indices::U32(i) => {
                (bytemuck::cast_slice(i), true, i.len(), i.iter().max().map(|&i| i as usize))
            }
        };
        if index_count == 0 || !index_count.is_multiple_of(3) {
            return Err(Error::Invalid(format!("{index_count} indices are not triangles")));
        }
        if highest.is_some_and(|i| i >= count) {
            return Err(Error::Invalid(format!("an index is past the {count} vertices")));
        }
        let index_count = u32::try_from(index_count)
            .map_err(|_| Error::Invalid("more than 4 billion indices".into()))?;
        let (packed, joints) = pack_all(data.vertices)?;
        let vertices = self.device.create_buffer(
            BufferKind::Vertex,
            size_of_val(&*packed) as u64,
            bytemuck::cast_slice(&packed),
            data.dynamic,
        )?;
        let indices =
            self.device.create_buffer(BufferKind::Index, bytes.len() as u64, bytes, false)?;
        Ok(MeshId(self.meshes.insert(Mesh {
            vertices,
            indices,
            wide,
            index_count,
            vertex_count: count,
            dynamic: data.dynamic,
            joints,
            bounds: MeshBounds::new(data.vertices),
        })))
    }

    /// Replaces the vertices of a dynamic mesh, from the next frame on.
    pub fn update_mesh(&mut self, id: MeshId, vertices: &[Vertex]) -> Result<()> {
        let mesh = self.meshes.get_mut(id.0).ok_or_else(|| missing("mesh", id.0))?;
        if !mesh.dynamic || vertices.len() != mesh.vertex_count {
            return Err(Error::Invalid(format!(
                "mesh {:#x} takes updates of {} vertices: {}",
                id.0, mesh.vertex_count, mesh.dynamic
            )));
        }
        let (packed, joints) = pack_all(vertices)?;
        mesh.joints = joints;
        mesh.bounds = MeshBounds::new(vertices);
        begin(self.device.as_mut(), &mut self.waited)?;
        self.device.write_buffer(mesh.vertices, bytemuck::cast_slice(&packed))
    }

    pub fn destroy_mesh(&mut self, id: MeshId) -> Result<()> {
        let mesh = self.meshes.remove(id.0).ok_or_else(|| missing("mesh", id.0))?;
        self.device.destroy_buffer(mesh.vertices);
        self.device.destroy_buffer(mesh.indices);
        Ok(())
    }

    /// An empty sheet.
    pub fn create_sheet(&mut self) -> SheetId {
        SheetId(self.sheets.insert(Sheet::default()))
    }

    /// Replaces everything on a sheet, from the next frame on. It stays there until the next time, so a
    /// menu that does not change costs nothing here. The runs follow each other through the pieces.
    pub fn update_sheet(&mut self, id: SheetId, pieces: &[Piece], runs: &[Run]) -> Result<()> {
        self.begin()?;
        let sheet = self.sheets.get_mut(id.0).ok_or_else(|| missing("sheet", id.0))?;
        sheet.replace(self.device.as_mut(), pieces, runs)
    }

    pub fn destroy_sheet(&mut self, id: SheetId) -> Result<()> {
        let sheet = self.sheets.remove(id.0).ok_or_else(|| missing("sheet", id.0))?;
        sheet.destroy(self.device.as_mut());
        Ok(())
    }

    pub fn create_texture(
        &mut self,
        source: TextureSource,
        usage: TextureUse,
    ) -> Result<TextureId> {
        let image;
        let (size, format, levels) = match source {
            TextureSource::Pixels { size, format, levels } => (size, format, levels.to_vec()),
            TextureSource::Dds(bytes) => {
                image = Pixels::dds(bytes)?;
                (image.size, image.format, image.levels.iter().map(Vec::as_slice).collect())
            }
            TextureSource::File(path) => {
                let bytes = std::fs::read(path)
                    .map_err(|source| Error::File { path: path.to_owned(), source })?;
                image = Pixels::dds(&bytes)?;
                (image.size, image.format, image.levels.iter().map(Vec::as_slice).collect())
            }
        };
        if size.contains(&0) || size.iter().any(|&edge| edge > 16384) {
            return Err(Error::Invalid(format!("texture size {size:?}")));
        }
        let blocks = !matches!(format, PixelFormat::Rgba8 | PixelFormat::Rgba16Float);
        if blocks && size.iter().any(|edge| !edge.is_multiple_of(4)) {
            return Err(Error::Unsupported(format!(
                "block compressed texture of {size:?}; edges must be multiples of 4"
            )));
        }
        let chain = size[0].max(size[1]).ilog2() as usize + 1;
        let fits =
            |(level, data): (usize, &&[u8])| data.len() == format.bytes(dds::level(size, level));
        if !(1..=chain).contains(&levels.len()) || !levels.iter().enumerate().all(fits) {
            return Err(Error::Invalid(format!("mip levels of a {size:?} texture")));
        }
        let format = match (format, usage) {
            (PixelFormat::Rgba8, TextureUse::Color) => Format::Rgba8Srgb,
            (PixelFormat::Rgba8, TextureUse::Data) => Format::Rgba8,
            // Numbers of this kind are linear whatever they are for.
            (PixelFormat::Rgba16Float, _) => Format::Rgba16Float,
            (PixelFormat::Bc1, TextureUse::Color) => Format::Bc1Srgb,
            (PixelFormat::Bc1, TextureUse::Data) => Format::Bc1,
            (PixelFormat::Bc2, TextureUse::Color) => Format::Bc2Srgb,
            (PixelFormat::Bc2, TextureUse::Data) => Format::Bc2,
            (PixelFormat::Bc3, TextureUse::Color) => Format::Bc3Srgb,
            (PixelFormat::Bc3, TextureUse::Data) => Format::Bc3,
            // Two numbers without a colour.
            (PixelFormat::Bc5, _) => Format::Bc5,
            (PixelFormat::Bc7, TextureUse::Color) => Format::Bc7Srgb,
            (PixelFormat::Bc7, TextureUse::Data) => Format::Bc7,
        };
        let desc = TextureDesc { levels, ..TextureDesc::target(size, format) };
        let texture = self.device.create_texture(&desc)?;
        let entry = TextureEntry { texture, materials: 0, released: false };
        Ok(TextureId(self.textures.insert(entry)))
    }

    /// The image itself goes when the last material that uses it is destroyed.
    pub fn destroy_texture(&mut self, id: TextureId) -> Result<()> {
        let entry = self.textures.get_mut(id.0).filter(|t| !t.released);
        entry.ok_or_else(|| missing("texture", id.0))?.released = true;
        if let Some(index) = self.skies.iter().position(|sky| sky.id == id) {
            let sky = self.skies.swap_remove(index);
            self.groups.clear(self.device.as_mut());
            for texture in [sky.light, sky.small] {
                self.device.destroy_texture(texture);
            }
            for buffer in sky.settings {
                self.device.destroy_buffer(buffer);
            }
        }
        self.collect_texture(id);
        Ok(())
    }

    fn collect_texture(&mut self, id: TextureId) {
        if self.textures.get(id.0).is_some_and(|t| t.released && t.materials == 0)
            && let Some(entry) = self.textures.remove(id.0)
        {
            // Strokes may have had it on them.
            for target in self.targets.iter_mut() {
                target.forget(self.device.as_mut(), entry.texture);
            }
            self.sheet.groups.forget(self.device.as_mut(), entry.texture);
            self.device.destroy_texture(entry.texture);
        }
    }

    fn texture(&self, id: TextureId) -> Result<Texture> {
        usable(&self.textures, id)
    }

    /// Makes a surface function ready for materials.
    pub fn create_surface(&mut self, code: SurfaceCode) -> SurfaceId {
        let start = code.file.start();
        let pipelines = vec![];
        SurfaceId(self.surfaces.insert(SurfaceEntry {
            code,
            pipelines,
            start,
            materials: 0,
            released: false,
        }))
    }

    /// Materials that have it keep it until they are destroyed too.
    pub fn destroy_surface(&mut self, id: SurfaceId) -> Result<()> {
        let entry = self.surfaces.get_mut(id.0).filter(|entry| !entry.released);
        entry.ok_or_else(|| missing("surface", id.0))?.released = true;
        self.collect_surface(id);
        Ok(())
    }

    fn collect_surface(&mut self, id: SurfaceId) {
        let done = |entry: &SurfaceEntry| entry.released && entry.materials == 0;
        if self.surfaces.get(id.0).is_some_and(done)
            && let Some(entry) = self.surfaces.remove(id.0)
        {
            self.groups.clear(self.device.as_mut());
            for (_, pipeline) in entry.pipelines {
                self.device.destroy_pipeline(pipeline);
            }
        }
    }

    /// Makes a technique ready for materials.
    pub fn create_technique(&mut self, code: TechniqueCode) -> TechniqueId {
        let entry = TechniqueEntry { code, pipelines: vec![], materials: 0, released: false };
        TechniqueId(self.techniques.insert(entry))
    }

    /// The last one that was made with a name.
    pub fn technique(&self, name: &str) -> Option<TechniqueId> {
        let mut all = self.techniques.entries().filter(|(_, entry)| !entry.released);
        let found = all.rfind(|(_, entry)| entry.code.scene.name == name);
        found.map(|(id, _)| TechniqueId(id))
    }

    /// Materials that have it keep it until they are destroyed too.
    pub fn destroy_technique(&mut self, id: TechniqueId) -> Result<()> {
        let entry = self.techniques.get_mut(id.0).filter(|entry| !entry.released);
        entry.ok_or_else(|| missing("technique", id.0))?.released = true;
        self.collect_technique(id);
        Ok(())
    }

    fn collect_technique(&mut self, id: TechniqueId) {
        let done = |entry: &TechniqueEntry| entry.released && entry.materials == 0;
        if self.techniques.get(id.0).is_some_and(done)
            && let Some(entry) = self.techniques.remove(id.0)
        {
            self.groups.clear(self.device.as_mut());
            for (_, pipeline) in entry.pipelines {
                self.device.destroy_pipeline(pipeline);
            }
        }
    }

    pub fn create_material(&mut self, material: &Material) -> Result<MaterialId> {
        let surface = |i: usize| material.cover.and_then(|cover| cover.surfaces[i]);
        let surfaces = [surface(0), surface(1), surface(2)];
        let colors = surfaces.map(|s| s.map(|s| s.base_color));
        let normals = surfaces.map(|s| s.and_then(|s| s.normal));
        let textures = [
            material.base_color,
            material.normal,
            material.specular,
            material.cover.map(|cover| cover.mask),
            colors[0].or(material.technique.and_then(|technique| technique.second)),
            colors[1].or(material.technique.and_then(|technique| technique.around)),
            colors[2],
            normals[0],
            normals[1],
            normals[2],
            material.occlusion,
            material.emission_map,
        ];
        let mut bound = [self.white; 12];
        for (slot, id) in bound.iter_mut().zip(textures) {
            if let Some(id) = id {
                *slot = self.texture(id)?;
            }
        }
        let flag = |on: bool| if on { 1.0 } else { 0.0 };
        let cutoff = match material.alpha {
            Alpha::Mask(cutoff) => cutoff,
            // Below the smallest step that a texture has.
            Alpha::Blend => material.margin.max(1.0 / 512.0),
            _ => 0.0,
        };
        let file = material.surface.map(|id| {
            let entry = self.surfaces.get(id.0).filter(|entry| !entry.released);
            Ok::<_, Error>(entry.ok_or_else(|| missing("surface", id.0))?.code.file.clone())
        });
        let file = file.transpose()?;
        if file.is_some() && material.alpha == Alpha::Multiply {
            return Err(Error::Invalid("a surface that multiplies has no function".into()));
        }
        if let Some(Technique { id, .. }) = material.technique {
            let entry = self.techniques.get(id.0).filter(|entry| !entry.released);
            entry.ok_or_else(|| missing("technique", id.0))?;
            if file.is_some() {
                let both = "a material has a function of an author or a technique, and not both";
                return Err(Error::Invalid(both.into()));
            }
        }
        let holes = file.as_ref().is_some_and(|file| file.holes);
        // An author who decides on what is covered can make holes in anything.
        let cutoff = if holes { cutoff.max(1.0 / 512.0) } else { cutoff };
        let blends = material.alpha == Alpha::Blend;
        let limit = material.reflectance_limit.clamp(0.0, 1.0);
        let metal = material.metal.unwrap_or(Metal { color: [0.0; 3], share: 0.0 });
        let numbers = material.reflectance.iter().chain([&material.roughness, &cutoff, &limit]);
        let numbers = numbers.chain(&metal.color).chain([&metal.share]);
        let numbers = numbers.chain(&material.normal_scale);
        let numbers = numbers.chain(&material.emission).chain([&material.occlusion_strength]);
        let finish = match material.finish {
            Finish::Plain => -1.0,
            Finish::Metallic(share) => share.clamp(0.0, 1.0),
            Finish::Glossy => -2.0,
        };
        let numbers = numbers.chain([&finish]);
        let cover = surfaces.map(|s| s.map_or([0.0; 4], |s| four(s.color, s.repeat)));
        let place = material.cover.map_or([0.0; 4], |Cover { mask_scale, mask_offset, .. }| {
            [mask_scale[0], mask_scale[1], mask_offset[0], mask_offset[1]]
        });
        let gloss = material.technique.map_or([0.0; 4], |by| four(by.gloss, by.power));
        let numbers = numbers.chain(&material.color).chain(cover.as_flattened()).chain(&place);
        let numbers = numbers.chain(&gloss);
        if !numbers.copied().all(f32::is_finite) {
            return Err(Error::Invalid(format!("{material:?}")));
        }
        let constants = MaterialConstants {
            color: material.color,
            reflectance: four(material.reflectance, material.roughness.clamp(0.0, 1.0)),
            options: [
                cutoff,
                flag(material.normal.is_some()),
                flag(!material.unlit),
                flag(material.alpha == Alpha::Add),
            ],
            // Something half covered keeps half the light out, and a shadow map only knows all or none.
            limits: [limit, if blends { 0.5 } else { cutoff }, flag(material.receives_shadow), 0.0],
            cover,
            cover_options: four(
                normals.map(|normal| flag(normal.is_some())),
                flag(material.cover.is_some()),
            ),
            cover_place: place,
            metal: four(metal.color, metal.share.clamp(0.0, 1.0)),
            finish: [
                material.normal_scale[0],
                material.normal_scale[1],
                finish,
                flag(material.occlusion.is_some()) * material.occlusion_strength.clamp(0.0, 1.0),
            ],
            emission: four(material.emission, 0.0),
            gloss,
        };
        let solid = cutoff >= 0.5;
        let pipelines = match material.surface.and_then(|id| self.surfaces.get_mut(id.0)) {
            Some(SurfaceEntry { code, pipelines: known, .. }) => {
                let device = self.device.as_mut();
                pipelines_for(material, solid, holes, |way| {
                    if let Some((_, pipeline)) = known.iter().find(|(known, _)| *known == way) {
                        return Ok(*pipeline);
                    }
                    let pipeline = match way.is_shadow() {
                        true => way.pipeline(device, &code.shadow)?,
                        false => way.pipeline(device, code.scene.get(way.version)?)?,
                    };
                    known.push((way, pipeline));
                    Ok(pipeline)
                })?
            }
            None if let Some(by) = material.technique
                && let Some(entry) = self.techniques.get_mut(by.id.0) =>
            {
                let device = self.device.as_mut();
                let shadows = &self.scene.ways;
                pipelines_for(material, solid, holes, |way| {
                    let known = if way.is_shadow() { shadows } else { &entry.pipelines };
                    if let Some((_, pipeline)) = known.iter().find(|(known, _)| *known == way) {
                        return Ok(*pipeline);
                    }
                    let pipeline = way.pipeline(device, entry.code.scene.get(way.version)?)?;
                    entry.pipelines.push((way, pipeline));
                    Ok(pipeline)
                })?
            }
            None => pipelines_for(material, solid, holes, |way| {
                let found = self.scene.ways.iter().find(|(known, _)| *known == way);
                Ok(found.ok_or_else(|| Error::Invalid(format!("{material:?}")))?.1)
            })?,
        };
        let bytes = bytemuck::bytes_of(&constants);
        let constants =
            self.device.create_buffer(BufferKind::Uniform, bytes.len() as u64, bytes, false)?;
        let bindings = self.device.create_bindings(
            self.scene.any(),
            1,
            &[
                Resource::Buffer(constants),
                Resource::Texture(bound[0]),
                Resource::Texture(bound[1]),
                Resource::Texture(bound[2]),
                Resource::Sampler(Sampler::Surface),
                Resource::Texture(bound[3]),
                Resource::Sampler(Sampler::Image),
                Resource::Texture(bound[4]),
                Resource::Texture(bound[5]),
                Resource::Texture(bound[6]),
                Resource::Texture(bound[7]),
                Resource::Texture(bound[8]),
                Resource::Texture(bound[9]),
                Resource::Texture(bound[10]),
                Resource::Texture(bound[11]),
            ],
        )?;
        for id in textures.into_iter().flatten() {
            if let Some(entry) = self.textures.get_mut(id.0) {
                entry.materials += 1;
            }
        }
        if let Some(entry) = material.surface.and_then(|id| self.surfaces.get_mut(id.0)) {
            entry.materials += 1;
        }
        self.unlit = true;
        let technique = material.technique.map(|technique| technique.id);
        if let Some(entry) = technique.and_then(|id| self.techniques.get_mut(id.0)) {
            entry.materials += 1;
        }
        Ok(MaterialId(self.materials.insert(MaterialEntry {
            alpha: material.alpha,
            two_sided: material.two_sided,
            casts_shadow: material.casts_shadow
                && (!material.alpha.transparent() || blends && material.writes_depth),
            constants,
            bindings,
            textures,
            pipelines,
            lit: None,
            lit_ways: lit_ways(material, solid, holes),
            surface: material.surface,
            technique,
            after: material.technique.is_some_and(|technique| technique.after),
            reach: file.filter(|file| file.displaces).map_or(0.0, |file| file.reach),
        })))
    }

    pub fn destroy_material(&mut self, id: MaterialId) -> Result<()> {
        let entry = self.materials.remove(id.0).ok_or_else(|| missing("material", id.0))?;
        self.device.destroy_bindings(entry.bindings);
        self.device.destroy_buffer(entry.constants);
        for id in entry.textures.into_iter().flatten() {
            if let Some(texture) = self.textures.get_mut(id.0) {
                texture.materials -= 1;
            }
            self.collect_texture(id);
        }
        if let Some(id) = entry.surface {
            if let Some(surface) = self.surfaces.get_mut(id.0) {
                surface.materials -= 1;
            }
            self.collect_surface(id);
        }
        if let Some(id) = entry.technique {
            if let Some(technique) = self.techniques.get_mut(id.0) {
                technique.materials -= 1;
            }
            self.collect_technique(id);
        }
        Ok(())
    }

    /// Makes the steps of a pack ready for frames.
    pub fn create_visuals(&mut self, code: &VisualsCode) -> Result<VisualsId> {
        Ok(VisualsId(self.visuals.insert(VisualsEntry::new(self.device.as_mut(), code)?)))
    }

    pub fn destroy_visuals(&mut self, id: VisualsId) -> Result<()> {
        let entry = self.visuals.remove(id.0).ok_or_else(|| missing("visuals", id.0))?;
        for target in self.targets.iter_mut() {
            target.drop_own(self.device.as_mut());
            target.groups.clear(self.device.as_mut());
        }
        entry.destroy(self.device.as_mut());
        Ok(())
    }

    /// Makes what the materials that are there need in frames with visuals. The first such frame does it by itself,
    /// which takes a while with Direct3D 11. `run` is that of [`SurfaceCode::new`].
    pub fn prepare_visuals(&mut self, run: impl FnOnce(usize, Job)) -> Result<()> {
        if !self.unlit {
            return Ok(());
        }
        let api = self.device.adapter().api;
        // Whose shader in which version, and what of it is wanted.
        type Wanted = (Source, Version, Vec<(ShaderStage, &'static str)>);
        let mut wanted: Vec<Wanted> = vec![];
        let mut want = |source: Source, way: Way| {
            let Some(fragment) = way.fragment else { return };
            let known = wanted.iter_mut().find(|(s, v, _)| (*s, *v) == (source, way.version));
            let stages = match known {
                Some((.., stages)) => stages,
                None => {
                    wanted.push((source, way.version, vec![(ShaderStage::Vertex, "vertex")]));
                    let last = wanted.len() - 1;
                    &mut wanted[last].2
                }
            };
            if !stages.contains(&(ShaderStage::Fragment, fragment)) {
                stages.push((ShaderStage::Fragment, fragment));
            }
        };
        let missing: Vec<u32> = {
            let bare = self.materials.entries().filter(|(_, material)| material.lit.is_none());
            bare.map(|(id, _)| id).collect()
        };
        for id in &missing {
            let Some(material) = self.materials.get(*id) else { continue };
            for way in material.ways() {
                want(material.source(way), way);
            }
        }
        wanted.retain(|(source, version, _)| {
            self.versions(*source).is_some_and(|v| !v.has(*version))
        });
        let made: Vec<std::sync::OnceLock<Result<Shader>>> =
            wanted.iter().map(|_| std::sync::OnceLock::new()).collect();
        let gone = || Error::Invalid("a shader is gone".into());
        let texts = wanted.iter().map(|(source, ..)| self.versions(*source).ok_or_else(gone));
        let texts = texts.collect::<Result<Vec<&Versions>>>()?;
        let make = |n: usize| {
            let (_, version, stages) = &wanted[n];
            let mut shader = texts[n].make(*version)?;
            compile(&mut shader, api, stages)?;
            Ok(shader)
        };
        run(wanted.len(), &|n| _ = made[n].get_or_init(|| make(n)));
        // Whoever ran it may have left some out.
        let made: Vec<_> = made
            .into_iter()
            .enumerate()
            .map(|(n, cell)| cell.into_inner().unwrap_or_else(|| make(n)))
            .collect();
        for ((source, version, _), shader) in wanted.into_iter().zip(made) {
            let shader = shader?;
            if let Some(versions) = self.versions_mut(source) {
                versions.keep(version, shader);
            }
        }

        for id in missing {
            let Some(material) = self.materials.get(id) else { continue };
            let LitWays { facts, main, edges } = material.lit_ways;
            let source = |way| material.source(way);
            let sources = [facts.map(source), Some(source(main)), edges.map(source)];
            let mut find = |source: Option<Source>, way: Option<Way>| match (source, way) {
                (Some(source), Some(way)) => self.lit_pipeline(source, way).map(Some),
                _ => Ok(None),
            };
            let facts = find(sources[0], facts)?;
            let main = find(sources[1], Some(main))?;
            let edges = find(sources[2], edges)?;
            let (Some(main), Some(material)) = (main, self.materials.get_mut(id)) else { continue };
            material.lit = Some(LitPipelines { facts, main, edges });
        }
        if self.scene.backdrop_facts.is_none() {
            let pipeline = self.device.create_pipeline(&PipelineDesc {
                shader: self.scene.versions.get(Version::Facts)?,
                vertex: "backdrop",
                fragment: Some("backdrop_facts"),
                streams: &[],
                colors: &FACTS,
                depth: Depth::Behind,
                blend: Blend::Replace,
                two_sided: true,
            })?;
            self.scene.backdrop_facts = Some(pipeline);
        }
        self.unlit = false;
        Ok(())
    }

    fn versions(&self, source: Source) -> Option<&Versions> {
        match source {
            Source::Engine => Some(&self.scene.versions),
            Source::Surface(id) => self.surfaces.get(id.0).map(|entry| &entry.code.scene),
            Source::Technique(id) => self.techniques.get(id.0).map(|entry| &entry.code.scene),
        }
    }

    fn versions_mut(&mut self, source: Source) -> Option<&mut Versions> {
        match source {
            Source::Engine => Some(&mut self.scene.versions),
            Source::Surface(id) => self.surfaces.get_mut(id.0).map(|entry| &mut entry.code.scene),
            Source::Technique(id) => {
                self.techniques.get_mut(id.0).map(|entry| &mut entry.code.scene)
            }
        }
    }

    /// A pipeline of a shader, made the first time.
    fn lit_pipeline(&mut self, source: Source, way: Way) -> Result<Pipeline> {
        let gone = || Error::Invalid("a shader is gone".into());
        let (versions, known) = match source {
            Source::Engine => (&mut self.scene.versions, &mut self.scene.ways),
            Source::Surface(id) => {
                let entry = self.surfaces.get_mut(id.0).ok_or_else(gone)?;
                (&mut entry.code.scene, &mut entry.pipelines)
            }
            Source::Technique(id) => {
                let entry = self.techniques.get_mut(id.0).ok_or_else(gone)?;
                (&mut entry.code.scene, &mut entry.pipelines)
            }
        };
        if let Some((_, pipeline)) = known.iter().find(|(known, _)| *known == way) {
            return Ok(*pipeline);
        }
        let pipeline = way.pipeline(self.device.as_mut(), versions.get(way.version)?)?;
        known.push((way, pipeline));
        Ok(pipeline)
    }

    /// An image for `render` to draw into.
    pub fn create_target(&mut self, desc: &TargetDesc) -> Result<TargetId> {
        if desc.size.contains(&0) || desc.size.iter().any(|&edge| edge > 16384) {
            return Err(Error::Invalid(format!("target size {:?}", desc.size)));
        }
        let format = match desc.format {
            TargetFormat::Rgba8 => Format::Rgba8,
            TargetFormat::Bgra8 => Format::Bgra8,
            TargetFormat::Rgba16Float => Format::Rgba16Float,
        };
        let texture = self.device.create_texture(&TextureDesc {
            shared: desc.shared,
            ..TextureDesc::target(desc.size, format)
        })?;
        let target = Target::new(self.device.as_mut(), texture, desc.size, desc.format)?;
        Ok(TargetId(self.targets.insert(target)))
    }

    /// A target that another Direct3D 11 device on the same card created as shared.
    pub fn open_target(&mut self, handle: u64) -> Result<TargetId> {
        let (texture, size, format) = self.device.open_shared_texture(handle)?;
        let format = match format {
            Format::Bgra8 => TargetFormat::Bgra8,
            Format::Rgba16Float => TargetFormat::Rgba16Float,
            _ => TargetFormat::Rgba8,
        };
        let target = Target::new(self.device.as_mut(), texture, size, format)?;
        Ok(TargetId(self.targets.insert(target)))
    }

    /// The handle by which other devices open a target created as shared.
    pub fn shared_handle(&self, id: TargetId) -> Result<u64> {
        let target = self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?;
        self.device.shared_handle(target.texture)
    }

    pub fn destroy_target(&mut self, id: TargetId) -> Result<()> {
        let target = self.targets.remove(id.0).ok_or_else(|| missing("target", id.0))?;
        self.culling.forget(self.device.as_mut());
        if let Some(crowd) = &mut self.crowd {
            crowd.forget(self.device.as_mut());
        }
        target.destroy(self.device.as_mut());
        Ok(())
    }

    /// Whether what is made of this can be drawn on members of a crowd: it hides what is behind it, and no function of an
    /// author moves or paints it.
    pub fn fits_crowd(&self, material: MaterialId) -> bool {
        let own = self.materials.get(material.0);
        own.is_some_and(|own| !own.alpha.transparent() && !own.after && own.surface.is_none())
    }

    /// Takes somebody into the crowd whom [`Frame::crowd`] moves. The graphics card keeps what he wears and holds and his
    /// last poses, so that a frame only has to tell where he is and how far he has come. `rest` leads from the space of
    /// his model at rest to that of each of his bones. None if he does not fit in, and then he has to be among
    /// [`Frame::draws`]. That also goes for everybody after the first error.
    pub fn add_member(&mut self, rest: &[Affine], parts: &[CrowdPart]) -> Result<Option<MemberId>> {
        if self.has_no_crowd {
            return Ok(None);
        }
        let mut about = vec![];
        for part in parts {
            let mesh = self.meshes.get(part.mesh.0).ok_or_else(|| missing("mesh", part.mesh.0))?;
            let material = self.materials.get(part.material.0);
            let material = material.ok_or_else(|| missing("material", part.material.0))?;
            let hangs = part.hangs.is_none_or(|(joint, _)| (joint as usize) < rest.len());
            let fits = self.fits_crowd(part.material)
                && hangs
                && (!part.bends || mesh.joints as usize <= rest.len());
            if !fits {
                return Ok(None);
            }
            about.push((material.state(), mesh.index_count, &mesh.bounds));
        }
        let device = self.device.as_mut();
        let crowd = match &mut self.crowd {
            Some(crowd) => crowd,
            none => {
                // Until it is made.
                self.has_no_crowd = true;
                let crowd = none.insert(Crowd::new(device)?);
                self.has_no_crowd = false;
                crowd
            }
        };
        crowd.add(device, rest, parts, &about)
    }

    pub fn remove_member(&mut self, member: MemberId) {
        if let Some(crowd) = &mut self.crowd {
            crowd.remove(member);
        }
    }

    /// Prepares a window for [`Self::show`]. With `synced`, a picture stays for at least one refresh
    /// of the screen, and `show` waits when pictures come faster.
    ///
    /// # Safety
    /// The window has to live until the screen is destroyed or the renderer is dropped.
    pub unsafe fn create_screen(
        &mut self,
        window: &(impl HasWindowHandle + HasDisplayHandle),
        size: [u32; 2],
        synced: bool,
    ) -> Result<ScreenId> {
        let gone = |e| Error::Invalid(format!("the window has no handle: {e}"));
        let desc = ScreenDesc {
            window: window.window_handle().map_err(gone)?.as_raw(),
            display: window.display_handle().map_err(gone)?.as_raw(),
            size,
            synced,
        };
        Ok(ScreenId(self.device.create_screen(&desc)?.0))
    }

    /// Shows what a target holds, scaled to the window. The target is `Bgra8`, and the window may
    /// have changed its size.
    pub fn show(&mut self, screen: ScreenId, target: TargetId) -> Result<()> {
        self.show_if(screen, target, true).map(|_| ())
    }

    /// The same without waiting, which may have to be done again.
    pub fn try_show(&mut self, screen: ScreenId, target: TargetId) -> Result<Shown> {
        self.show_if(screen, target, false)
    }

    fn show_if(&mut self, screen: ScreenId, target: TargetId, waits: bool) -> Result<Shown> {
        let entry = self.targets.get(target.0).ok_or_else(|| missing("target", target.0))?;
        if entry.format != TargetFormat::Bgra8 {
            return Err(Error::Invalid(format!("a window cannot show {:?}", entry.format)));
        }
        self.device.show(Screen(screen.0), entry.texture, waits)
    }

    /// Whether a picture stays for at least one refresh of the screen from now on.
    pub fn set_synced(&mut self, screen: ScreenId, synced: bool) -> Result<()> {
        self.device.set_synced(Screen(screen.0), synced)
    }

    pub fn destroy_screen(&mut self, screen: ScreenId) {
        self.device.destroy_screen(Screen(screen.0));
    }

    /// Submits one image. The GPU may still be drawing when this returns.
    pub fn render(&mut self, id: TargetId, frame: &Frame) -> Result<Report> {
        self.render_over(id, frame, Over::default())
    }

    /// The same, with strokes over the scene and sheets over the finished picture.
    pub fn render_over(&mut self, id: TargetId, frame: &Frame, over: Over) -> Result<Report> {
        // The steps of a pack are read while the frame changes everything else.
        let packs = std::mem::take(&mut self.visuals);
        let report = self.render_with(&packs, id, frame, over);
        self.visuals = packs;
        report
    }

    fn render_with(
        &mut self,
        packs: &Slots<VisualsEntry>,
        id: TargetId,
        frame: &Frame,
        over: Over,
    ) -> Result<Report> {
        let start = Instant::now();
        let textures = &self.textures;
        self.strokes.collect(over.strokes, |id| usable(textures, id))?;
        let target = self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?;
        for sheet in over.sheets {
            let sheet = self.sheets.get(sheet.0).ok_or_else(|| missing("sheet", sheet.0))?;
            let pictures = sheet.runs().iter().filter_map(|run| run.picture);
            pictures.map(|id| usable(textures, id)).collect::<Result<Vec<_>>>()?;
            if target.format == TargetFormat::Rgba16Float {
                return Err(Error::Invalid(
                    "sheets go over finished pictures, not over light".into(),
                ));
            }
        }
        let (size, view_before) = (target.size, target.view);
        let passed = (frame.time - target.time).clamp(0.0, 1.0);
        let mut route = Route::new(frame);
        self.check(frame)?;
        let pack = frame.visuals.and_then(|visuals| Some((visuals, visuals.steps?)));
        let pack = pack.map(|(given, id)| {
            let entry = packs.get(id.0).ok_or_else(|| missing("visuals", id.0))?;
            Ok::<_, Error>((given, id, entry))
        });
        let pack = pack.transpose()?;
        let off: &[Place] = pack.map_or(&[], |(.., entry)| &entry.pack.off);
        route.temporal &= !off.contains(&Place::Smoothing);
        // Who smooths pictures by himself needs them moved in the same way.
        let smooths =
            |(given, _, entry): (_, _, &VisualsEntry)| entry.replaces(&given, Place::Smoothing);
        route.temporal |= frame.previous.is_some() && pack.is_some_and(smooths);
        if route.facts {
            self.prepare_visuals(crate::one_by_one)?;
        }
        let steady = frame.camera.view_projection()?;
        let casts = |l: &Light| l.casts_shadow && l.kind == LightKind::Directional;
        let sun = frame.lights.iter().position(casts);
        let maps = !off.contains(&Place::SunMaps);
        let kept = frame
            .sun_map
            .filter(|_| maps)
            .map(|id| self.sun_maps.get(id.0).ok_or_else(|| missing("map of the sun", id.0)));
        let kept = kept.transpose()?.map(|map| (map.texture, map.cascade, map.shadows));
        let shaded = match kept {
            Some((.., shadows)) => sun.map(|index| (index, shadows)),
            None => sun.zip(frame.effects.shadows.filter(|_| maps)),
        };
        let cascades = match (kept, shaded) {
            (None, Some((index, shadows))) => {
                cascades::fit(&frame.camera, &shadows, frame.lights[index].place.into())
            }
            _ => vec![],
        };
        let axes = sun.map(|index| light_axes(frame.lights[index].place.into()));
        let people = frame.shades.filter(|own| maps && !own.list.is_empty()).zip(axes);
        // Without anything that uses it, the frame before costs nothing.
        let previous = frame.previous.filter(|_| route.temporal || route.facts);
        previous.map_or(Ok(()), |previous| previous.check(frame))?;
        let mirror = frame.mirror.map(|height| {
            let camera = frame.camera.mirrored(height);
            Ok::<_, Error>((camera, camera.above(height)?))
        });
        let mirror = mirror.transpose()?;
        let shades = !off.contains(&Place::LampMaps);
        self.lamps.choose(frame, shades, &Planes::new(&steady));
        // New maps are empty, so they have to be there before anybody asks what has to be drawn.
        self.lamps.make_room(self.device.as_mut())?;
        self.arrange(frame, previous, &steady, &cascades, mirror.as_ref().map(|m| &m.1))?;
        route.after = self.placed.iter().any(|placed| {
            placed.seen & 1 != 0 && self.materials.get(placed.material.0).is_some_and(|m| m.after)
        });
        let mirror = mirror.filter(|_| route.after);

        // Something before this may have waited for the same frame already.
        let waited_before = self.waited;
        self.begin()?;
        let waited = std::mem::take(&mut self.waited);

        self.steps.clear();
        self.draw_blanks();
        let pictured = self.pictured(people.map(|(shades, _)| shades));
        let needed = Capacity {
            instances: self.instances.len() + pictured,
            joints: frame.joints.len() + people.map_or(0, |(shades, _)| shades.joints.len()),
            lights: frame.lights.len(),
            // With visuals the camera draws twice what covers. Lamps draw what they see.
            order: self.placed.len() * (2 + cascades.len() + usize::from(route.facts))
                + self.placed.iter().map(Placed::by_lamps).sum::<usize>()
                + pictured,
            values: self.values.len(),
        };
        self.make_room(needed)?;
        self.begin_crowd(frame)?;
        let shadow_map = match kept {
            Some((texture, ..)) => texture,
            None => self.draw_shadows(shaded.map(|(_, shadows)| shadows), &cascades)?,
        };
        self.draw_shades(frame, people)?;
        self.draw_lamp_maps()?;
        let sky = frame.sky_map.map(|map| self.prepare_sky(map.texture)).transpose()?;
        let [right, down] = route.shift(frame.index);
        let [width, height] = size.map(|edge| edge as f32);
        let shift = Vec3::new(2.0 * right / width, -2.0 * down / height, 0.0);
        let moved = Mat4::from_translation(shift) * steady;
        let whole = kept.map(|(_, cascade, _)| [cascade]);
        let maps = whole.as_ref().map_or(&*cascades, |whole| &whole[..]);
        let shaded = shaded.map(|(index, shadows)| (index, shadows, maps));
        let told = (kept.is_some() && shaded.is_some(), sun.filter(|_| people.is_some()));
        let mut shown = None;
        if let Some((camera, view)) = mirror {
            shown = Some(self.draw_mirror(id, frame, &view, (shadow_map, sky))?);
            let frame = Frame { camera, ..*frame };
            let route = Route { occlusion: false, temporal: false, after: false, ..route };
            let constants = constants(&frame, route, [view; 4], (shaded, told), sky.is_some());
            self.device.write_buffer(self.buffers.mirror, bytemuck::bytes_of(&constants))?;
        }
        let before = view_before.unwrap_or(steady);
        let ([lamps, lamp_numbers], lamp_maps) = self.lamps.write(self.device.as_mut(), frame)?;
        let made = Made {
            view: self.view,
            lamps,
            lamp_maps: lamp_maps.map(|map| map.unwrap_or(self.blank_shadow)),
            sun_maps: shadow_map,
        };
        if route.facts {
            let view = visuals::view(frame, size, [moved, before], [right, down], passed, shaded);
            self.device.write_buffer(self.view, bytemuck::bytes_of(&view))?;
        }
        let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
        (target.follows, target.time) = (frame.previous.is_some(), frame.time);
        let mut runner = None;
        if let Some((given, pack, entry)) = pack {
            let device = self.device.as_mut();
            entry.write(device, &given)?;
            runner = Some(Runner::new(pack, entry, given, made, device, target));
        }
        let images = (shadow_map, shown, sky);
        let late = self.draw_scene(
            id,
            frame,
            route,
            &moved,
            images,
            (&made, lamp_numbers, runner.as_mut()),
        )?;
        let views = [moved, steady, before, mirror.map_or(Mat4::IDENTITY, |mirror| mirror.1)];
        let constants = constants(frame, route, views, (shaded, told), sky.is_some());
        self.upload(frame, previous, &constants)?;

        let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
        let device = self.device.as_mut();
        let rest = (late, &mut self.strokes, runner.as_mut());
        target.finish(device, &self.screen, frame, route, rest, &mut self.steps)?;
        if !over.sheets.is_empty() {
            let to = (target.texture, target.size, target.format == TargetFormat::Bgra8);
            let sheets = over.sheets.iter().filter_map(|id| self.sheets.get(id.0));
            let find = |id| usable(&self.textures, id);
            self.sheet.draw(device, to, sheets, find, &mut self.steps)?;
        }
        target.view = Some(steady);
        let work = self.steps.work();
        let culled = !self.culling.is_empty();
        device.submit(&work, self.culling.report().filter(|_| culled))?;
        for sky in &mut self.skies {
            sky.ready = true;
        }
        let report = |work: &Work| match work {
            Work::Draw(pass) => PassReport {
                name: pass.name,
                calls: pass.draws.len(),
                triangles: pass
                    .draws
                    .iter()
                    .map(|d| u64::from(d.count / 3) * u64::from(d.instances))
                    .sum(),
            },
            Work::Compute { name, dispatches } => {
                PassReport { name, calls: dispatches.len(), triangles: 0 }
            }
        };
        Ok(Report {
            draws: frame.draws.len(),
            visible: self.placed.len(),
            joints: frame.joints.len(),
            passes: work.iter().map(report).collect(),
            cascades,
            cpu: start.elapsed() - (waited - waited_before),
            waited,
        })
    }

    fn check(&self, frame: &Frame) -> Result<()> {
        if let Some(shadows) = frame.effects.shadows {
            let Shadows { distance, cascades, resolution, split, softness } = shadows;
            if !(distance > 0.0 && (1..=CASCADES as u32).contains(&cascades))
                || !(64..=8192).contains(&resolution)
                || !((0.0..=1.0).contains(&split) && softness >= 0.0)
            {
                return Err(Error::Invalid(format!("{shadows:?}")));
            }
        }
        frame.shades.as_ref().map_or(Ok(()), Pictures::check)?;
        if let Some(Visuals { lamps: Some(lamps), .. }) = frame.visuals
            && !(64..=2048).contains(&lamps.resolution)
        {
            return Err(Error::Invalid(format!("{lamps:?}")));
        }
        // Both lists are empty if nobody is meant to ask.
        let given = frame.previous.filter(|p| !(p.transforms.is_empty() && p.joints.is_empty()));
        given.map_or(Ok(()), |previous| previous.check(frame))?;
        picture::check(frame)
    }

    /// Checks the draws, and lists those that the camera or a cascade sees, sorted.
    fn arrange(
        &mut self,
        frame: &Frame,
        previous: Option<Previous>,
        view: &Mat4,
        cascades: &[Cascade],
        mirror: Option<&Mat4>,
    ) -> Result<()> {
        let eye = Vec3::from(frame.camera.position);
        // The same list as in the frame before is almost in order already.
        let mut sorted = std::mem::take(&mut self.sorted);
        if sorted.len() != frame.draws.len() {
            sorted.clear();
            sorted.extend((0..frame.draws.len() as u32).map(|index| (SortKey::default(), index)));
        }
        let camera = Planes::new(view);
        let mirror = mirror.map(Planes::new);
        let lights: Vec<_> = cascades
            .iter()
            .map(|c| Planes::new(&Mat4::from_cols_array_2d(&c.view_projection)))
            .collect();
        // The joints of a crowd are many, so its draws are divided among the cores.
        let (meshes, materials) = (&self.meshes, &self.materials);
        let find = |(index, draw): (usize, &Draw)| {
            let key = sort_key((meshes, materials), frame, draw, index as u32, eye)?;
            // `sort_key` has found both.
            let (Some(mesh), Some(material)) =
                (meshes.get(draw.mesh.0), materials.get(draw.material.0))
            else {
                return Ok((key, None));
            };
            let first = draw.joints.first as usize;
            let joints = &frame.joints[first..first + draw.joints.count as usize];
            let mut bounds = mesh.bounds.at(&draw.transform, joints);
            bounds.extent += material.reach;
            let mut seen = u64::from(camera.see(&bounds));
            if material.casts_shadow {
                for (cascade, light) in lights.iter().enumerate() {
                    seen |= u64::from(light.see(&bounds)) << (cascade + 1);
                }
            }
            let covers = !material.alpha.transparent() && !material.after;
            if covers && mirror.as_ref().is_some_and(|mirror| mirror.see(&bounds)) {
                seen |= IN_MIRROR;
            }
            Ok((key, Some((bounds, seen))))
        };
        let draws = frame.draws.par_iter().enumerate().with_min_len(DRAWS_FOR_A_CORE);
        let found: Vec<Result<Found>> = draws.map(find).collect();
        let mut keys = Vec::with_capacity(found.len());
        let mut all_seen = Vec::with_capacity(found.len());
        for (index, found) in found.into_iter().enumerate() {
            let (key, seen) = found.map_err(|e| match e {
                Error::Invalid(text) => Error::Invalid(format!("draw {index}: {text}")),
                other => other,
            })?;
            keys.push(key);
            all_seen.push(seen);
        }
        sorted.iter_mut().for_each(|(key, index)| *key = keys[*index as usize]);
        // No two are the same, so it does not matter how they get into their order.
        sorted.par_sort_unstable();
        self.sorted = sorted;

        self.instances.clear();
        self.places_before.clear();
        self.value_places.clear();
        self.values.clear();
        self.placed.clear();
        self.culling.clear();
        let still_draws = frame.visuals.map_or(0, |visuals| visuals.still);
        let people = frame.shades.map_or([0; 2], |shades| shades.people);
        let mut last = None;
        for &(_, index) in &self.sorted {
            let draw = &frame.draws[index as usize];
            let (Some(mesh), Some(material), Some((bounds, mut seen))) = (
                self.meshes.get(draw.mesh.0),
                self.materials.get(draw.material.0),
                all_seen[index as usize],
            ) else {
                continue;
            };
            let is_rigid = draw.joints.count == 0;
            // What an author moves is never still.
            let still = (index as usize) < still_draws && is_rigid && material.reach == 0.0;
            if material.casts_shadow {
                let mark = lamps::marked(draw.mesh.0, draw.material.0, &draw.transform);
                seen |= self.lamps.see(&bounds, still.then_some(mark)) << LAMP_BITS;
            }
            let covers = !material.alpha.transparent() && !material.after;
            if seen == 0 {
                continue;
            }
            if frame.occlusion_culling && seen & 1 != 0 && covers {
                let this = Some((draw.mesh, draw.material));
                let next = (last != this).then_some(mesh.index_count);
                self.culling.add(self.placed.len() as u32, &bounds, next);
                last = this;
            }
            self.placed.push(Placed { mesh: draw.mesh, material: draw.material, seen, still });
            self.instances.push(Instance {
                place: draw.transform,
                color: draw.color,
                uv_offset: draw.uv_offset,
                first_joint: match is_rigid {
                    true if (people[0]..people[1]).contains(&index) => ON_SOMEBODY,
                    true => RIGID,
                    false => draw.joints.first,
                },
                light: frame.only_light.get(index as usize).copied().unwrap_or(EVERY_LIGHT),
            });
            if let Some(previous) = previous {
                self.places_before.push(previous.transforms[index as usize]);
            }
            let surface = material.surface.and_then(|id| self.surfaces.get(id.0));
            let found = frame.values.binary_search_by_key(&index, |values| values.draw);
            let own = found.ok().map(|found| frame.values[found]);
            let stood = previous.map_or(&draw.transform, |p| &p.transforms[index as usize]);
            let places = [&draw.transform, stood];
            let value = values_of(&mut self.values, surface, own, (index, frame.time), places)?;
            self.value_places.push(value);
        }
        self.order.clear();
        self.lamps.settle(frame.previous.is_none());
        Ok(())
    }

    /// Clears the images that stand in for missing ones, once.
    fn draw_blanks(&mut self) {
        if self.blanks_drawn {
            return;
        }
        self.blanks_drawn = true;
        self.steps.steps.extend([
            Step::Draw {
                name: "blank shadow",
                colors: vec![],
                depth: Some(Attachment::new(self.blank_shadow, Some(0.0))),
                draws: 0..0,
            },
            Step::Draw {
                name: "blank sky",
                colors: vec![Attachment::new(self.blank_sky, Some([0.0; 4]))],
                depth: None,
                draws: 0..0,
            },
        ]);
    }

    /// Adds calls for the instances that `choose` gives a pipeline, in their order. Neighbours
    /// with the same mesh and material become one call, or two if `choose` gives another pipeline
    /// that goes over them again.
    fn add_calls(
        &mut self,
        groups: [Option<Bindings>; 2],
        choose: impl Fn(&Placed, &MaterialEntry) -> Option<(Pipeline, Option<Pipeline>)>,
    ) -> Range<usize> {
        self.add_masked_calls(groups, None, choose)
    }

    /// The same with the images that say how open each point is to the light.
    fn add_masked_calls(
        &mut self,
        groups: [Option<Bindings>; 2],
        masks: Option<Bindings>,
        choose: impl Fn(&Placed, &MaterialEntry) -> Option<(Pipeline, Option<Pipeline>)>,
    ) -> Range<usize> {
        let first = self.steps.calls.len();
        let mut last = None;
        // Where the calls of the last instance begin.
        let mut latest = first;
        for (instance, placed) in (0..).zip(&self.placed) {
            // `arrange` found both.
            let (Some(mesh), Some(material)) =
                (self.meshes.get(placed.mesh.0), self.materials.get(placed.material.0))
            else {
                continue;
            };
            let Some((pipeline, again)) = choose(placed, material) else { continue };
            let at = self.order.len() as u32;
            self.order.push(instance);
            if last == Some((placed.mesh, placed.material)) {
                self.steps.calls[latest..].iter_mut().for_each(|call| call.instances += 1);
                continue;
            }
            last = Some((placed.mesh, placed.material));
            latest = self.steps.calls.len();
            let call = DrawCall {
                pipeline,
                bindings: bindings_of(groups, masks, material),
                streams: [Some(mesh.vertices), Some(self.buffers.order)],
                indices: Some((mesh.indices, mesh.wide)),
                count: mesh.index_count,
                first_instance: at,
                instances: 1,
                arguments: None,
            };
            self.steps.calls.push(call);
            self.steps.calls.extend(again.map(|pipeline| DrawCall { pipeline, ..call }));
        }
        first..self.steps.calls.len()
    }

    /// Puts the people of the crowd where they belong, if there are any in this frame.
    fn begin_crowd(&mut self, frame: &Frame) -> Result<()> {
        let Some(crowd) = &mut self.crowd else { return Ok(()) };
        crowd.is_drawn = frame.crowd.is_some() && !crowd.is_empty();
        let Some(own) = frame.crowd.filter(|_| crowd.is_drawn) else { return Ok(()) };
        let device = self.device.as_mut();
        crowd.begin(device, &own, &mut self.steps)?;
        if std::mem::take(&mut crowd.has_moved) {
            self.groups.clear(device);
        }
        Ok(())
    }

    /// Adds the work that finds who of the crowd is in a view, and then the calls for them. `hidden` leaves out those whom
    /// others hide in the picture of this target.
    fn add_crowd_calls(
        &mut self,
        (lane, round): (Lane, Round),
        view: &Mat4,
        hidden: Option<TargetId>,
        (groups, masks): ([Option<Bindings>; 2], Option<Bindings>),
        choose: impl Fn(&MaterialEntry) -> Option<Pipeline>,
    ) -> Result<()> {
        let Some(crowd) = self.crowd.as_mut().filter(|crowd| crowd.is_drawn) else { return Ok(()) };
        let tiles = hidden.and_then(|id| self.targets.get(id.0)?.tiles.as_ref());
        let (device, lane) = (self.device.as_mut(), lane as usize);
        crowd.look(device, lane, view, tiles, round, &mut self.steps)?;
        self.repeat_crowd_calls((lane, round), (groups, masks), choose);
        Ok(())
    }

    /// The calls alone, for a view that has been looked at already.
    fn repeat_crowd_calls(
        &mut self,
        (lane, round): (usize, Round),
        (groups, masks): ([Option<Bindings>; 2], Option<Bindings>),
        choose: impl Fn(&MaterialEntry) -> Option<Pipeline>,
    ) {
        let Some(crowd) = self.crowd.as_ref().filter(|crowd| crowd.is_drawn) else { return };
        let Some((order, numbers, mut place)) = crowd.draws(lane, round) else { return };
        for batch in &crowd.drawn {
            // `add_member` found both.
            if let (Some(mesh), Some(material)) =
                (self.meshes.get(batch.mesh.0), self.materials.get(batch.material.0))
                && let Some(pipeline) = choose(material)
            {
                self.steps.calls.push(DrawCall {
                    pipeline,
                    bindings: bindings_of(groups, masks, material),
                    streams: [Some(mesh.vertices), Some(order)],
                    indices: Some((mesh.indices, mesh.wide)),
                    count: mesh.index_count,
                    first_instance: 0,
                    instances: 0,
                    arguments: Some((numbers, place)),
                });
            }
            place += cull::NUMBERS;
        }
    }

    /// The group of a shadow pass for the crowd.
    fn crowd_shadow_group(&mut self, constants: Buffer) -> Result<Option<Bindings>> {
        let Some(crowd) = self.crowd.as_ref().filter(|crowd| crowd.is_drawn) else {
            return Ok(None);
        };
        let Instances { instances, joints, .. } = crowd.instances();
        let resources = [constants, instances, joints].map(Resource::Buffer);
        let pipeline = self.scene.any_shadow();
        self.groups.get(self.device.as_mut(), pipeline, &resources).map(Some)
    }

    /// Adds a pass for each cascade, and returns the image that holds them.
    fn draw_shadows(&mut self, shadows: Option<Shadows>, cascades: &[Cascade]) -> Result<Texture> {
        let Some(shadows) = shadows else { return Ok(self.blank_shadow) };
        let shape = [shadows.resolution, shadows.cascades];
        let map = match self.shadow_map {
            Some((map, known)) if known == shape => map,
            old => {
                if let Some((texture, _)) = old {
                    self.groups.clear(self.device.as_mut());
                    self.device.destroy_texture(texture);
                }
                let desc = TextureDesc::target([shape[0]; 2], Format::Depth32Float);
                let desc = TextureDesc { layers: Some(shape[1]), ..desc };
                let map = self.device.create_texture(&desc)?;
                self.shadow_map = Some((map, shape));
                map
            }
        };
        let names = ["shadow 0", "shadow 1", "shadow 2", "shadow 3"];
        for ((layer, cascade), name) in (0..).zip(cascades).zip(names) {
            let mut draws = self.cascade_calls(layer, cascade)?;
            let constants = self.buffers.cascades[layer as usize];
            if let Some(group) = self.crowd_shadow_group(constants)? {
                let view = Mat4::from_cols_array_2d(&cascade.view_projection);
                let lane = Lane::CASCADES[layer as usize];
                let groups = ([Some(group), None], None);
                let shadow = |own: &MaterialEntry| own.casts_shadow.then_some(own.pipelines.shadow);
                self.add_crowd_calls((lane, Round::First), &view, None, groups, shadow)?;
                draws.end = self.steps.calls.len();
            }
            self.steps.steps.push(Step::Draw {
                name,
                colors: vec![],
                depth: Some(Attachment { texture: map, layer, clear: Some(0.0) }),
                draws,
            });
        }
        Ok(map)
    }

    /// Adds the calls for what a cascade sees, without the crowd.
    fn cascade_calls(&mut self, layer: u32, cascade: &Cascade) -> Result<Range<usize>> {
        let constants = self.buffers.cascades[layer as usize];
        self.device.write_buffer(constants, bytemuck::bytes_of(&cascade.view_projection))?;
        let resources = [constants, self.buffers.instances, self.buffers.joints];
        let resources = resources.map(Resource::Buffer);
        let pipeline = self.scene.any_shadow();
        let group = self.groups.get(self.device.as_mut(), pipeline, &resources)?;
        let groups = [Some(group), self.values_group(true)?];
        Ok(self.add_calls(groups, |placed, material| {
            let seen = placed.seen >> (layer + 1) & 1 != 0;
            seen.then_some((material.pipelines.shadow, None))
        }))
    }

    /// Draws of people whose pictures are not those that are kept.
    fn pictured(&self, shades: Option<Shades>) -> usize {
        let Some(shades) = shades else { return 0 };
        let old = shades.list.iter().filter(|own| self.pictures.is_old(own, shades.edge));
        old.map(|own| (own.draws[2] - own.draws[0]) as usize).sum()
    }

    /// Adds the pass with the pictures of people that are drawn anew, and tells the surfaces where all of them are.
    fn draw_shades(&mut self, frame: &Frame, shades: Option<(Shades, [Vec3; 3])>) -> Result<()> {
        self.shade_sheet = None;
        let Some((shades, axes)) = shades else { return Ok(()) };
        self.shade_sheet = shades.sheet.map(|id| usable(&self.textures, id)).transpose()?;
        let (image, is_new) =
            self.pictures.image(self.device.as_mut(), &mut self.groups, shades.edge)?;
        let begun = self.steps.calls.len();
        for shade in shades.list {
            if !self.pictures.is_old(shade, shades.edge) {
                continue;
            }
            let [first, extra, end] = shade.draws;
            let Some(all) = self.room(&shades, first..end)? else { continue };
            let rooms = [all, self.room(&shades, first..extra)?.unwrap_or(all)];
            let view = self.pictures.view(self.device.as_mut(), (shade, rooms), &shades, &axes)?;
            let resources = [view, self.buffers.instances, self.buffers.joints];
            let resources = resources.map(Resource::Buffer);
            let pipeline = self.scene.any_shadow();
            let group = self.groups.get(self.device.as_mut(), pipeline, &resources)?;
            let groups = [Some(group), self.values_group(true)?];
            let device = self.device.as_mut();
            self.steps.calls.push(self.pictures.emptied(device, &mut self.groups, view)?);
            for index in first..end {
                let draw = &shades.draws[index as usize];
                let Some(mesh) = self.meshes.get(draw.mesh.0) else { continue };
                let material = self.materials.get(draw.material.0);
                let material = material.ok_or_else(|| missing("material", draw.material.0))?;
                if !material.casts_shadow {
                    continue;
                }
                let surface = material.surface.and_then(|id| self.surfaces.get(id.0));
                let (about, places) = ((index, frame.time), [&draw.transform; 2]);
                let value = values_of(&mut self.values, surface, None, about, places)?;
                self.value_places.push(value);
                self.order.push(self.instances.len() as u32);
                self.instances.push(Instance {
                    place: draw.transform,
                    color: draw.color,
                    uv_offset: draw.uv_offset,
                    first_joint: match draw.joints.count {
                        0 => RIGID,
                        _ => frame.joints.len() as u32 + draw.joints.first,
                    },
                    light: EVERY_LIGHT,
                });
                self.steps.calls.push(DrawCall {
                    pipeline: material.pipelines.picture,
                    bindings: bindings_of(groups, None, material),
                    streams: [Some(mesh.vertices), Some(self.buffers.order)],
                    indices: Some((mesh.indices, mesh.wide)),
                    count: mesh.index_count,
                    first_instance: self.order.len() as u32 - 1,
                    instances: 1,
                    arguments: None,
                });
            }
        }
        let draws = begun..self.steps.calls.len();
        if is_new || !draws.is_empty() {
            let colors = vec![Attachment::new(image, is_new.then_some([0.0; 4]))];
            self.steps.steps.push(Step::Draw {
                name: "people's shadows",
                colors,
                depth: None,
                draws,
            });
        }
        self.pictures.write(self.device.as_mut(), &shades, &axes)
    }

    /// Draws what the sun sees of these draws, once and for all, for [`Frame::sun_map`].
    pub fn create_sun_map(&mut self, desc: &SunMapDesc, draws: &[Draw]) -> Result<SunMapId> {
        let SunMapDesc { towards, low, high, resolution, softness } = *desc;
        let fits = (low.iter().zip(&high))
            .all(|(low, high)| low < high && (high - low).is_finite())
            && Vec3::from(towards).length() > 1e-3
            && (64..=8192).contains(&resolution)
            && softness >= 0.0;
        if !fits {
            return Err(Error::Invalid(format!("{desc:?}")));
        }
        let cascade = cascades::cover(desc);
        let camera = Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 0.1, 1.0);
        let frame = Frame { draws, ..Frame::new(camera) };
        let view = Mat4::from_cols_array_2d(&cascade.view_projection);
        self.arrange(&frame, None, &view, &[cascade], None)?;
        let image = TextureDesc::target([resolution; 2], Format::Depth32Float);
        let image = TextureDesc { layers: Some(1), ..image };
        let texture = self.device.create_texture(&image)?;
        self.begin()?;
        self.steps.clear();
        self.draw_blanks();
        self.make_room(Capacity {
            instances: self.instances.len(),
            joints: 0,
            lights: 0,
            order: self.placed.len(),
            values: self.values.len(),
        })?;
        let draws = self.cascade_calls(0, &cascade)?;
        self.steps.steps.push(Step::Draw {
            name: "shadows of the scene",
            colors: vec![],
            depth: Some(Attachment::new(texture, Some(0.0))),
            draws,
        });
        let buffers = &self.buffers;
        let mut write = |buffer, bytes| self.device.write_buffer(buffer, bytes);
        write(buffers.instances, bytemuck::cast_slice(&self.instances))?;
        write(buffers.order, bytemuck::cast_slice(&self.order))?;
        if !self.values.is_empty() {
            write(buffers.value_places, bytemuck::cast_slice(&self.value_places))?;
            write(buffers.values, bytemuck::cast_slice(&self.values))?;
        }
        self.device.submit(&self.steps.work(), None)?;
        let shadows = Shadows {
            distance: f32::MAX,
            cascades: 1,
            resolution,
            split: 0.0,
            softness: softness * cascade.texel,
        };
        Ok(SunMapId(self.sun_maps.insert(SunMap { texture, cascade, shadows })))
    }

    pub fn destroy_sun_map(&mut self, id: SunMapId) -> Result<()> {
        let map = self.sun_maps.remove(id.0).ok_or_else(|| missing("map of the sun", id.0))?;
        self.groups.clear(self.device.as_mut());
        self.device.destroy_texture(map.texture);
        Ok(())
    }

    /// The box around some draws of people. Nothing if there are none.
    fn room(&self, shades: &Shades, draws: Range<u32>) -> Result<Option<Room>> {
        let mut all: Option<[Vec3; 2]> = None;
        for draw in &shades.draws[draws.start as usize..draws.end as usize] {
            let JointRange { first, count } = draw.joints;
            let mesh = self.meshes.get(draw.mesh.0);
            let mesh = mesh.ok_or_else(|| missing("mesh", draw.mesh.0))?;
            if count != 0 && count < mesh.joints {
                let text = format!("{count} joints for a mesh that uses {}", mesh.joints);
                return Err(Error::Invalid(text));
            }
            let joints = &shades.joints[first as usize..(first + count) as usize];
            let Bounds { center, extent } = mesh.bounds.at(&draw.transform, joints);
            let (low, high) = (center - extent, center + extent);
            all = Some(all.map_or([low, high], |own| [own[0].min(low), own[1].max(high)]));
        }
        Ok(all.map(|[low, high]| [(low + high) / 2.0, (high - low) / 2.0]))
    }

    /// Adds the passes that draw what lamps see, as far as anything about it has changed.
    fn draw_lamp_maps(&mut self) -> Result<()> {
        let Some([still_map, moving_map]) = self.lamps.images() else { return Ok(()) };
        for (layer, still) in self.lamps.passes() {
            let view = self.lamps.view(self.device.as_mut(), layer)?;
            let resources = [view, self.buffers.instances, self.buffers.joints];
            let resources = resources.map(Resource::Buffer);
            let pipeline = self.scene.any_shadow();
            let group = self.groups.get(self.device.as_mut(), pipeline, &resources)?;
            let groups = [Some(group), self.values_group(true)?];
            let first = self.steps.calls.len();
            if !still {
                let copied = self.lamps.copied(self.device.as_mut(), view, still_map)?;
                self.steps.calls.push(copied);
            }
            let bit = LAMP_BITS + layer;
            let draws = self.add_calls(groups, |placed, material| {
                let seen = placed.seen >> bit & 1 != 0 && placed.still == still;
                seen.then_some((material.pipelines.shadow, None))
            });
            let texture = if still { still_map } else { moving_map };
            self.steps.steps.push(Step::Draw {
                name: "lamp maps",
                colors: vec![],
                depth: Some(Attachment { texture, layer: layer as u32, clear: Some(0.0) }),
                draws: first..draws.end,
            });
        }
        Ok(())
    }

    /// The light of a sky map and the map itself. Adds passes that make the light the first time.
    fn prepare_sky(&mut self, id: TextureId) -> Result<[Texture; 2]> {
        let source = self.texture(id)?;
        let known = self.skies.iter().position(|sky| sky.id == id);
        let index = match known {
            Some(index) => index,
            None => {
                let device = self.device.as_mut();
                let desc = TextureDesc::target(SKY_SIZE, Format::Rgba16Float);
                let small = device.create_texture(&desc)?;
                let layers = Some(SKY_ROUGHNESS.len() as u32 + 1);
                let light = device.create_texture(&TextureDesc { layers, ..desc })?;
                let mut settings = vec![];
                for roughness in SKY_ROUGHNESS {
                    let values = [roughness, 0.0, 0.0, 0.0];
                    let bytes = bytemuck::bytes_of(&values);
                    settings.push(device.create_buffer(BufferKind::Uniform, 16, bytes, false)?);
                }
                self.skies.push(Sky { id, light, small, settings, ready: false });
                self.skies.len() - 1
            }
        };
        let sky = &self.skies[index];
        if !sky.ready {
            let device = self.device.as_mut();
            let mut step = |pipeline, setting: usize, from, to| {
                let resources = [
                    Resource::Buffer(sky.settings[setting]),
                    Resource::Texture(from),
                    Resource::Sampler(Sampler::Panorama),
                ];
                let group = self.groups.get(device, pipeline, &resources)?;
                self.steps.screen("sky", pipeline, group, to);
                Ok::<_, Error>(())
            };
            let layer = |layer| Attachment { texture: sky.light, layer, clear: Some([0.0; 4]) };
            let small = Attachment::new(sky.small, Some([0.0; 4]));
            step(self.scene.sky_shrink, 0, source, small)?;
            step(self.scene.sky_shrink, 0, source, layer(0))?;
            for i in 1..SKY_ROUGHNESS.len() {
                step(self.scene.sky_blur, i, sky.small, layer(i as u32))?;
            }
            let last = SKY_ROUGHNESS.len() as u32;
            step(self.scene.sky_irradiance, 0, sky.small, layer(last))?;
        }
        Ok([sky.light, source])
    }

    /// The buffers with the values of bodies, for whatever has a function of an author.
    fn values_group(&mut self, shadow: bool) -> Result<Option<Bindings>> {
        let mut ways = self.surfaces.iter().flat_map(|entry| &entry.pipelines);
        let one = ways.find(|(way, _)| way.is_shadow() == shadow).map(|(_, pipeline)| *pipeline);
        let Some(pipeline) = one else { return Ok(None) };
        let resources = [self.buffers.value_places, self.buffers.values].map(Resource::Buffer);
        self.groups.of(self.device.as_mut(), pipeline, 2, &resources).map(Some)
    }

    /// Adds calls whose numbers a round of culling writes, one for each batch.
    fn add_culled_calls(
        &mut self,
        groups: [Option<Bindings>; 2],
        masks: Option<Bindings>,
        choose: impl Fn(&MaterialEntry) -> Option<Pipeline>,
        round: Round,
    ) -> Range<usize> {
        let first = self.steps.calls.len();
        let Some((order, numbers, mut place)) = self.culling.draws(round) else { return 0..0 };
        for batch in &self.culling.batches {
            let placed = self.placed[batch.instance as usize];
            // `arrange` found both.
            if let (Some(mesh), Some(material)) =
                (self.meshes.get(placed.mesh.0), self.materials.get(placed.material.0))
                && let Some(pipeline) = choose(material)
            {
                self.steps.calls.push(DrawCall {
                    pipeline,
                    bindings: bindings_of(groups, masks, material),
                    streams: [Some(mesh.vertices), Some(order)],
                    indices: Some((mesh.indices, mesh.wide)),
                    count: batch.indices,
                    first_instance: 0,
                    instances: if round == Round::First { batch.count } else { 0 },
                    arguments: Some((numbers, place)),
                });
            }
            place += cull::NUMBERS;
        }
        first..self.steps.calls.len()
    }

    /// Where the shaders find the draws of the frame.
    fn instances(&self) -> Instances {
        let FrameBuffers { instances, joints, places_before, joints_before, .. } = self.buffers;
        Instances { instances, joints, places_before, joints_before }
    }

    /// The same for the crowd, if there is one in the frame.
    fn crowd_instances(&self) -> Option<Instances> {
        self.crowd.as_ref().filter(|crowd| crowd.is_drawn).map(Crowd::instances)
    }

    /// The bindings that all draws of a pass share. `last` are the images that only what is drawn after the rest
    /// can read.
    fn scene_group(
        &mut self,
        constants: Buffer,
        own: Instances,
        shadow_map: Texture,
        sky: Option<[Texture; 2]>,
        last: Option<[Texture; 3]>,
    ) -> Result<Bindings> {
        let [sky_light, sky_map] = sky.unwrap_or([self.blank_sky, self.white]);
        let [behind, depth, mirrored] = last.unwrap_or([self.white; 3]);
        let sheet = self.shade_sheet.unwrap_or(self.white);
        let buffers = &self.buffers;
        let resources = [
            Resource::Buffer(constants),
            Resource::Buffer(own.instances),
            Resource::Buffer(own.joints),
            Resource::Buffer(buffers.lights),
            Resource::Buffer(own.places_before),
            Resource::Buffer(own.joints_before),
            Resource::Texture(shadow_map),
            Resource::Sampler(Sampler::Shadow),
            Resource::Texture(sky_light),
            Resource::Texture(sky_map),
            Resource::Sampler(Sampler::Panorama),
            Resource::Texture(behind),
            Resource::Texture(depth),
            Resource::Texture(mirrored),
            Resource::Buffer(self.pictures.constants()),
            Resource::Texture(self.pictures.latest().unwrap_or(self.white)),
            Resource::Texture(sheet),
        ];
        self.groups.get(self.device.as_mut(), self.scene.any(), &resources)
    }

    /// Adds the pass that draws what the mirror shows.
    fn draw_mirror(
        &mut self,
        id: TargetId,
        frame: &Frame,
        view: &Mat4,
        (shadow_map, sky): (Texture, Option<[Texture; 2]>),
    ) -> Result<Texture> {
        let constants = self.buffers.mirror;
        let group = self.scene_group(constants, self.instances(), shadow_map, sky, None)?;
        let groups = [Some(group), self.values_group(false)?];
        let mut draws = self.add_calls(groups, |placed, material| {
            (placed.seen & IN_MIRROR != 0).then(|| (material.pipelines.main[0], None))
        });
        if let Some(own) = self.crowd_instances() {
            let group = self.scene_group(constants, own, shadow_map, sky, None)?;
            let main = |material: &MaterialEntry| Some(material.pipelines.main[0]);
            let groups = ([Some(group), None], None);
            self.add_crowd_calls((Lane::Mirror, Round::First), view, None, groups, main)?;
            draws.end = self.steps.calls.len();
        }
        if frame.sky_map.is_some_and(|map| map.visible) {
            self.steps.calls.push(whole_screen(self.scene.backdrop[0], Some(group)));
            draws.end += 1;
        }
        let device = self.device.as_mut();
        let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
        let color = target.image(device, Image::Mirror)?;
        let depth = target.image(device, Image::MirrorDepth)?;
        let background = picture::held(frame.background, frame.encoded);
        self.steps.steps.push(Step::Draw {
            name: "mirror",
            colors: vec![Attachment::new(color, Some(background))],
            depth: Some(Attachment::new(depth, Some(0.0))),
            draws,
        });
        Ok(color)
    }

    /// The images that say how open each point is to the light, and the maps of lamps.
    fn masks_group(
        &mut self,
        id: TargetId,
        made: &Made,
        numbers: Buffer,
        runner: Option<&Runner>,
    ) -> Result<Bindings> {
        let target = self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?;
        let [first, second] =
            [Image::LampsFirst, Image::LampsSecond].map(|image| target.latest(image));
        let replaces =
            |place| runner.is_some_and(|runner| runner.entry.replaces(&runner.given, place));
        let flag = |on: bool| if on { 1.0 } else { 0.0 };
        let open = target.latest(Image::Open);
        let values: [f32; 4] = [
            flag(open.is_some()),
            flag(first.is_some() || second.is_some()),
            flag(replaces(Place::SunLight)),
            flag(replaces(Place::LampLight)),
        ];
        let metres = target.latest(Image::Metres).unwrap_or(self.white);
        self.device.write_buffer(self.masks, bytemuck::bytes_of(&values))?;
        // Any pipeline for frames with visuals has this group.
        let lit = self.materials.iter().find_map(|material| material.lit);
        let lit = lit.ok_or_else(|| Error::Invalid("nothing to draw with visuals".into()))?;
        let resources = [
            Resource::Buffer(self.masks),
            Resource::Buffer(made.lamps),
            Resource::Buffer(numbers),
            Resource::Texture(made.lamp_maps[0]),
            Resource::Texture(made.lamp_maps[1]),
            Resource::Texture(metres),
            Resource::Texture(open.unwrap_or(self.white)),
            Resource::Texture(first.unwrap_or(self.white)),
            Resource::Texture(second.unwrap_or(self.white)),
        ];
        self.groups.of(self.device.as_mut(), lit.main, 3, &resources)
    }

    /// Adds the scene pass. Returns the draws that come after it, and the transparent ones that need a pass of
    /// their own.
    ///
    /// With visuals, depth comes first. Then steps find out how open everything is to the light, and the scene is
    /// drawn where the depth has it.
    fn draw_scene(
        &mut self,
        id: TargetId,
        frame: &Frame,
        route: Route,
        view: &Mat4,
        (shadow_map, mirror, sky): (Texture, Option<Texture>, Option<[Texture; 2]>),
        (made, numbers, mut runner): (&Made, Buffer, Option<&mut Runner>),
    ) -> Result<[Range<usize>; 2]> {
        let constants = self.buffers.constants;
        let group = self.scene_group(constants, self.instances(), shadow_map, sky, None)?;
        let groups = [Some(group), self.values_group(false)?];
        let crowd = match self.crowd_instances() {
            Some(own) => Some(self.scene_group(constants, own, shadow_map, sky, None)?),
            None => None,
        };
        let layered = usize::from(route.layered());
        let shown = frame.sky_map.is_some_and(|map| map.visible);
        let mut masks = None;
        let opaque = if route.facts {
            let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
            let to = target.facts_attachments(self.device.as_mut())?;
            let facts = |material: &MaterialEntry| material.lit.and_then(|lit| lit.facts);
            let ((colors, depth), mut draws) =
                self.draw_covers(id, view, (groups, crowd), to, "surfaces", facts)?;
            if let Some(pipeline) = self.scene.backdrop_facts.filter(|_| shown) {
                self.steps.calls.push(whole_screen(pipeline, Some(group)));
                draws.end = self.steps.calls.len();
            }
            let depth = Some(depth);
            self.steps.steps.push(Step::Draw { name: "surfaces", colors, depth, draws });

            let device = self.device.as_mut();
            let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
            if let Some(runner) = runner.as_deref_mut() {
                let mut color = self.white;
                runner.until(Place::Scene, device, target, &mut color, &mut self.steps)?;
            }
            masks = Some(self.masks_group(id, made, numbers, runner.as_deref())?);
            let lit = |material: &MaterialEntry| material.lit.map(|lit| lit.main);
            let eye = Lane::Eye as usize;
            let first = self.steps.calls.len();
            let crowd = ([crowd, None], masks);
            if self.culling.is_empty() {
                self.add_masked_calls(groups, masks, |placed, material| {
                    lit(material).filter(|_| material.covers(placed)).map(|main| (main, None))
                });
                self.repeat_crowd_calls((eye, Round::First), crowd, lit);
            } else {
                for round in [Round::First, Round::Second] {
                    self.add_culled_calls(groups, masks, lit, round);
                    self.repeat_crowd_calls((eye, round), crowd, lit);
                }
            }
            first..self.steps.calls.len()
        } else {
            0..0
        };
        let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
        let device = self.device.as_mut();
        let to = target.scene_attachments(device, route, frame.background)?;
        let ((colors, depth), opaque) = match route.facts {
            true => (to, opaque),
            false => {
                let main = |material: &MaterialEntry| Some(material.pipelines.main[layered]);
                self.draw_covers(id, view, (groups, crowd), to, "scene", main)?
            }
        };
        if shown {
            self.steps.calls.push(whole_screen(self.scene.backdrop[layered], Some(group)));
        }
        let end = self.steps.calls.len();
        let apart = layered != 0 || route.after || route.facts;
        let transparent = self.add_masked_calls(groups, masks, |placed, material| {
            let clear = material.alpha.transparent() && !material.after;
            let wanted = placed.seen & 1 != 0 && clear;
            wanted.then(|| match material.lit.filter(|_| route.facts) {
                Some(lit) => (lit.main, lit.edges),
                None => (material.pipelines.main[0], material.pipelines.edges),
            })
        });
        let (draws, rest) = match apart {
            true => (opaque.start..end, transparent),
            false => (opaque.start..transparent.end, 0..0),
        };
        let whole = self.culling.is_empty() || route.facts;
        let name = if whole { "scene" } else { "scene again" };
        let seen_depth = depth.texture;
        self.steps.steps.push(Step::Draw { name, colors, depth: Some(depth), draws });
        if !route.after {
            return Ok([0..0, rest]);
        }
        let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
        let behind = target.image(self.device.as_mut(), Image::Behind)?;
        let last = Some([behind, seen_depth, mirror.unwrap_or(self.white)]);
        let group = self.scene_group(constants, self.instances(), shadow_map, sky, last)?;
        let after = self.add_masked_calls([Some(group), groups[1]], masks, |placed, material| {
            let wanted = placed.seen & 1 != 0 && material.after;
            wanted.then(|| match material.lit.filter(|_| route.facts) {
                Some(lit) => (lit.main, None),
                None => (material.pipelines.main[0], None),
            })
        });
        Ok([after, rest])
    }

    /// Adds the calls for what covers what is behind it. If some of it is hidden, what the first look finds gets a pass
    /// of its own. Gives the attachments and the calls for the pass that is left to add.
    fn draw_covers(
        &mut self,
        id: TargetId,
        view: &Mat4,
        (groups, crowd): ([Option<Bindings>; 2], Option<Bindings>),
        (mut colors, mut depth): SceneImages,
        name: &'static str,
        choose: impl Fn(&MaterialEntry) -> Option<Pipeline> + Copy,
    ) -> Result<(SceneImages, Range<usize>)> {
        let crowd = ([crowd, None], None);
        if self.culling.is_empty() {
            let mut draws = self.add_calls(groups, |placed, material| {
                choose(material)
                    .filter(|_| material.covers(placed))
                    .map(|pipeline| (pipeline, None))
            });
            self.add_crowd_calls((Lane::Eye, Round::First), view, None, crowd, choose)?;
            draws.end = self.steps.calls.len();
            return Ok(((colors, depth), draws));
        }
        let device = self.device.as_mut();
        self.culling.upload(device)?;
        let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
        let tiles = match &mut target.tiles {
            Some(tiles) => tiles,
            none => none.insert(Tiles::new(device, target.size)?),
        };
        self.culling.round(device, tiles, Round::First, None, &mut self.steps)?;
        let mut draws = self.add_culled_calls(groups, None, choose, Round::First);
        self.add_crowd_calls((Lane::Eye, Round::First), view, Some(id), crowd, choose)?;
        draws.end = self.steps.calls.len();
        self.steps.steps.push(Step::Draw {
            name,
            colors: colors.clone(),
            depth: Some(depth),
            draws,
        });
        // The second round adds to what the first one drew.
        colors.iter_mut().for_each(|color| color.clear = None);
        depth.clear = None;
        let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
        if let Some(tiles) = &mut target.tiles {
            let drawn = Some((depth.texture, *view));
            let device = self.device.as_mut();
            self.culling.round(device, tiles, Round::Second, drawn, &mut self.steps)?;
        }
        let mut draws = self.add_culled_calls(groups, None, choose, Round::Second);
        self.add_crowd_calls((Lane::Eye, Round::Second), view, Some(id), crowd, choose)?;
        draws.end = self.steps.calls.len();
        Ok(((colors, depth), draws))
    }

    fn upload(
        &mut self,
        frame: &Frame,
        previous: Option<Previous>,
        constants: &FrameConstants,
    ) -> Result<()> {
        let light = |light: &Light| match light.kind {
            LightKind::Directional => LightConstants {
                place: four(Vec3::from(light.place).normalize_or_zero().into(), 0.0),
                color: four(light.color, 0.0),
            },
            LightKind::Point => LightConstants {
                place: four(light.place, 1.0),
                color: four(light.color, light.range),
            },
        };
        let lights: Vec<_> = frame.lights.iter().map(light).collect();
        let more = frame.shades.map_or(&[][..], |shades| shades.joints);
        self.joints.clear();
        let joints = match more {
            [] => frame.joints,
            _ => {
                self.joints.extend(frame.joints.iter().chain(more));
                &self.joints
            }
        };
        let buffers = &self.buffers;
        let mut write = |buffer, bytes| self.device.write_buffer(buffer, bytes);
        write(buffers.constants, bytemuck::bytes_of(constants))?;
        write(buffers.instances, bytemuck::cast_slice(&self.instances))?;
        write(buffers.joints, bytemuck::cast_slice(joints))?;
        write(buffers.lights, bytemuck::cast_slice(&lights))?;
        write(buffers.order, bytemuck::cast_slice(&self.order))?;
        if !self.values.is_empty() {
            write(buffers.value_places, bytemuck::cast_slice(&self.value_places))?;
            write(buffers.values, bytemuck::cast_slice(&self.values))?;
        }
        if let Some(previous) = previous {
            write(buffers.places_before, bytemuck::cast_slice(&self.places_before))?;
            write(buffers.joints_before, bytemuck::cast_slice(previous.joints))?;
        }
        Ok(())
    }

    /// Blocks until the GPU has finished everything submitted.
    pub fn wait(&mut self) -> Result<()> {
        self.device.wait()
    }

    /// The target's pixels in its own format, top row first. Blocks.
    pub fn read(&mut self, id: TargetId) -> Result<Vec<u8>> {
        self.read_layer(id, Layer::Picture)
    }

    /// An image of the latest frame, top row first. Blocks.
    pub fn read_layer(&mut self, id: TargetId, layer: Layer) -> Result<Vec<u8>> {
        let target = self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?;
        let texture = match layer {
            Layer::Picture => Some(target.texture),
            Layer::Depth => target.latest(Image::Depth),
            Layer::Motion => target.latest(Image::Motion),
            Layer::AmbientOcclusion => target.latest(Image::Shade),
        };
        let texture = texture
            .ok_or_else(|| Error::Invalid(format!("the latest frame did not draw {layer:?}")))?;
        self.device.read_texture(texture)
    }

    pub fn target_size(&self, id: TargetId) -> Result<[u32; 2]> {
        Ok(self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?.size)
    }
}

/// Checks a draw, and says where it belongs among the others.
fn sort_key(
    (meshes, materials): (&Slots<Mesh>, &Slots<MaterialEntry>),
    frame: &Frame,
    draw: &Draw,
    index: u32,
    eye: Vec3,
) -> Result<SortKey> {
    let mesh = meshes.get(draw.mesh.0).ok_or_else(|| missing("mesh", draw.mesh.0))?;
    let material = materials.get(draw.material.0);
    let material = material.ok_or_else(|| missing("material", draw.material.0))?;
    let joints = draw.joints;
    if joints.count > MOST_JOINTS {
        // The indices in the mesh lost their upper bits before they got here.
        return Err(Error::Invalid(format!(
            "a skeleton of {} joints, and vertices can only name {MOST_JOINTS}",
            joints.count
        )));
    }
    if joints.count != 0 {
        let end = u64::from(joints.first) + u64::from(joints.count);
        if joints.count < mesh.joints || end > frame.joints.len() as u64 {
            return Err(Error::Invalid(format!(
                "{joints:?} of {} joints for a mesh that uses {}",
                frame.joints.len(),
                mesh.joints
            )));
        }
    } else if joints.first as usize > frame.joints.len() {
        return Err(Error::Invalid(format!("{joints:?} of {} joints", frame.joints.len())));
    }
    let state = material.state();
    let (state, place) = match (material.alpha.transparent(), frame.order) {
        (false, _) => (state, 0),
        (true, TransparentOrder::AsGiven) => (u32::MAX, index),
        (true, TransparentOrder::FarToNear) => {
            let distance = eye.distance_squared(draw.transform.translation());
            (u32::MAX, !distance.to_bits())
        }
    };
    let pair = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    Ok((pair(state, place), pair(draw.material.0, draw.mesh.0)))
}

/// The groups of a call: those of the pass, with the material's between them.
fn bindings_of(
    [pass, values]: [Option<Bindings>; 2],
    masks: Option<Bindings>,
    material: &MaterialEntry,
) -> [Option<Bindings>; GROUPS] {
    [pass, Some(material.bindings), material.surface.and(values), masks]
}

/// Adds the values of a body whose material has a function of an author, and tells where they begin. Without any of its own
/// it has those that the file starts with. `about` is its place among the draws and the time of the frame, and `places` are
/// where it is and was.
fn values_of(
    values: &mut Vec<[f32; 4]>,
    surface: Option<&SurfaceEntry>,
    own: Option<BodyValues>,
    (index, time): (u32, f32),
    places: [&Affine; 2],
) -> Result<u32> {
    let Some(SurfaceEntry { start, .. }) = surface else { return Ok(0) };
    let first = values.len() as u32;
    let still = BodyValues { draw: index, seed: 0.0, time: [time; 2], now: start, before: start };
    let BodyValues { seed, time: [now, then], now: own, before, .. } = own.unwrap_or(still);
    if [own.len(), before.len()] != [start.len(); 2] {
        return Err(Error::Invalid(format!(
            "draw {index}: {} and {} groups of values for a surface with {}",
            own.len(),
            before.len(),
            start.len()
        )));
    }
    let [here, stood] = places.map(|place| place.translation().extend(0.0).into());
    values.extend([[seed, now, then, 0.0], here, stood]);
    values.extend(own.iter().chain(before));
    Ok(first)
}

/// The light with shadows by its place among the lights, how they are, and the maps.
type Shaded<'c> = (usize, Shadows, &'c [Cascade]);

/// `views` are the world to clip space matrices of this frame with its shift, without it, of the frame before, and
/// of the mirror. `kept` is set if the map of the sun is one of the whole scene, and `shades` is the light in which people
/// have shadows of their own.
fn constants(
    frame: &Frame,
    route: Route,
    views: [Mat4; 4],
    (shaded, (kept, shades)): (Option<Shaded>, (bool, Option<usize>)),
    sky: bool,
) -> FrameConstants {
    let camera = &frame.camera;
    let [right, up, forward] = [camera.right, camera.up, camera.forward].map(Vec3::from);
    let near = camera.near;
    let corner = forward + right * (camera.left_edge / near) + up * (camera.top_edge / near);
    let across = right * ((camera.right_edge - camera.left_edge) / near);
    let down = up * ((camera.bottom_edge - camera.top_edge) / near);
    let flag = |on: bool| if on { 1.0 } else { 0.0 };
    let map = frame.sky_map;
    let (Effects { normal_maps, specular, .. }, swell) = (frame.effects, frame.swell);
    let [view_projection, steady, steady_before, mirror] = views.map(|m| m.to_cols_array_2d());
    let mut constants = FrameConstants {
        view_projection,
        steady,
        steady_before,
        cascades: Zeroable::zeroed(),
        cascade_ends: [0.0; 4],
        cascade_texels: [1.0; 4],
        eye: four(camera.position, 1.0),
        forward: four(camera.forward, 0.0),
        corner: corner.extend(0.0).into(),
        across: across.extend(0.0).into(),
        down: down.extend(0.0).into(),
        sky: four(frame.sky, 0.0),
        ground: four(frame.ground, flag(frame.encoded)),
        sky_strength: map.map_or([0.0; 4], |map| four(map.strength, map.turn)),
        sky_radiance: map.map_or([0.0; 4], |map| four(map.light, 0.0)),
        fog: four(frame.fog.color, frame.fog.density),
        counts: [frame.lights.len() as f32, -1.0, 0.0, 0.0],
        switches: [
            flag(normal_maps),
            flag(specular),
            flag(sky),
            flag(frame.previous.is_some() && (route.layered() || route.facts)),
        ],
        numbers: [frame.time, flag(route.occlusion), 1.0, frame.gloss],
        mirror,
        depth: [near / (camera.far - near), camera.far * near / (camera.far - near), 0.0, 0.0],
        low_fog: low_fog(&frame.fog, 0.0),
        swell: [swell.runs[0], swell.runs[1], swell.gone, swell.slope],
        kept: [flag(kept), flag(shades.is_some()), 0.0, 0.0],
    };
    // Without a map, people are all that is in the way of the sun.
    constants.counts[1] = shades.map_or(-1.0, |index| index as f32);
    if let Some((index, shadows, cascades)) = shaded {
        for (i, cascade) in cascades.iter().enumerate() {
            constants.cascades[i] = cascade.to_map().to_cols_array_2d();
            constants.cascade_ends[i] = cascade.end;
            constants.cascade_texels[i] = cascade.texel;
        }
        constants.counts[1..].copy_from_slice(&[
            index as f32,
            cascades.len() as f32,
            shadows.softness,
        ]);
        constants.numbers[2] = shadows.resolution as f32;
    }
    constants
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_weights_always_add_up_to_one() {
        for weights in [[1.0, 0.0, 0.0, 0.0], [0.3, 0.3, 0.3, 0.1], [5.0, 1.0, 1.0, 0.0]] {
            let packed = pack(&Vertex { weights, ..Zeroable::zeroed() });
            assert_eq!(packed.weights.iter().map(|&w| u32::from(w)).sum::<u32>(), 65535);
        }
    }

    #[test]
    fn a_mesh_needs_the_joints_that_have_weight() {
        let vertex =
            Vertex { joints: [70, 3, 900, 0], weights: [0.5, 0.5, 0.0, 0.0], ..Zeroable::zeroed() };
        assert_eq!(pack_all(&[vertex]).unwrap().1, 71);
    }
}
