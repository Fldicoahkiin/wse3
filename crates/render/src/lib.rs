//! Draws what the caller describes each frame, on Vulkan or Direct3D 11, into an image.
//!
//! The library opens no window, runs no message loop and starts no thread. See `docs/design.md`
//! for the conventions and for how a frame is put together.

mod bounds;
mod cascades;
mod crowd;
mod cull;
mod dds;
mod frame;
mod gpu;
#[cfg(any(windows, test))]
mod kept;
mod lamps;
mod picture;
mod renderer;
mod shader;
mod shades;
mod sheet;
mod strokes;
mod surface;
mod technique;
mod versions;
mod visuals;

pub use cascades::Cascade;
pub use crowd::{
    Bone, CROWD_JOINTS, CROWD_PIECES, CrowdBones, CrowdFrame, CrowdPart, MemberId, Stance,
};
pub use cull::Culled;
pub use dds::{Image, PixelFormat};
pub use frame::{
    Adaptation, Affine, Alpha, AmbientOcclusion, Bloom, BodyValues, Camera, Cover, CoverSurface,
    Develop, Draw, EVERY_LIGHT, EffectValues, Effects, Finish, Fog, Frame, Indices, JointRange,
    LampShadows, Layer, Light, LightKind, LowFog, Material, MaterialId, MeshData, MeshId, Metal,
    Output, Previous, Shadows, SkyMap, SunMapDesc, SunMapId, SurfaceId, Swell, TargetDesc,
    TargetFormat, TargetId, Technique, TechniqueId, TextureId, TextureSource, TextureUse,
    ToneCurve, TransparentOrder, Vertex, Visuals, VisualsId, from_highlight,
};
pub use gpu::{
    Adapter, AdapterChoice, Api, Capabilities, DeviceOptions, Shown, adapters, keep_shaders_in,
};
pub use openwarband_surface::{Parameter, SurfaceFile, SurfaceProblem};
pub use openwarband_visuals::{Effect as PackEffect, MOST_LAMPS, Pack, Preset, Problem};
pub use renderer::{Over, PassReport, Renderer, Report, ScreenId};
pub use shades::{MOST_SHADES, Shade, Shades, light_axes};
pub use sheet::{Piece, Run, SheetId, SheetKind};
pub use strokes::{Stroke, StrokeCorner, StrokeKind};
pub use surface::{Job, SurfaceCode, one_by_one};
pub use technique::TechniqueCode;
pub use visuals::VisualsCode;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A value from the caller cannot be used.
    #[error("invalid input: {0}")]
    Invalid(String),
    /// The device or the system lacks something.
    #[error("not supported: {0}")]
    Unsupported(String),
    #[error("shader {name}: {message}")]
    Shader { name: String, message: String },
    /// An API call failed.
    #[error("{0}")]
    Device(String),
    /// The graphics card was reset or removed. Everything has to be created again.
    #[error("the graphics device was lost")]
    Lost,
    #[error("{path}: {source}")]
    File { path: std::path::PathBuf, source: std::io::Error },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[cfg(test)]
const NO_VALIDATION: &str = "the Vulkan validation layer is not loaded, see Test in README.md";
