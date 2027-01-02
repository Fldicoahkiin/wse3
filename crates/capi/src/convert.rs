//! Between the structures of the header and those of the renderer.

use super::{versions::Versions, *};
use openwarband_render::{
    Adaptation, Adapter, AdapterChoice, Affine, Alpha, AmbientOcclusion, Bloom, Camera, Cover,
    CoverSurface, DeviceOptions, Draw, Effects, Error, Fog, Frame, Layer, Light, LightKind,
    Material, Metal, Output, PixelFormat, Previous, Report, Shadows, SkyMap, Swell, TargetDesc,
    TargetFormat, TextureUse, ToneCurve, TransparentOrder, Vertex,
};

/// What a function returns when it fails.
pub(crate) struct Failure {
    pub code: openwarband_result,
    pub text: String,
}

impl Failure {
    pub fn new(code: openwarband_result, text: impl Into<String>) -> Self {
        Self { code, text: text.into() }
    }

    pub fn invalid(text: impl Into<String>) -> Self {
        Self::new(OPENWARBAND_ERROR_INVALID, text)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let code = match error {
            Error::Invalid(_) => OPENWARBAND_ERROR_INVALID,
            Error::Unsupported(_) => OPENWARBAND_ERROR_UNSUPPORTED,
            Error::Shader { .. } | Error::Device(_) => OPENWARBAND_ERROR_DEVICE,
            Error::Lost => OPENWARBAND_ERROR_LOST,
            Error::File { .. } => OPENWARBAND_ERROR_FILE,
        };
        Self::new(code, error.to_string())
    }
}

/// A structure that starts with its size and comes from the caller.
pub(crate) trait Input: Copy + Versions {
    const NAME: &'static str;
    const DEFAULT: Self;
    /// Size in the first version of the header.
    const FIRST: usize = Self::SIZES[0];

    /// Size in version 1.`minor`: that of the latest change up to then.
    fn size_in(minor: u32) -> usize {
        let sizes = Self::SIZES.iter().zip(Self::SINCE);
        sizes.take_while(|(_, since)| **since <= minor).last().map_or(0, |(size, _)| *size)
    }

    /// Copies as much as the caller has, over the defaults.
    ///
    /// # Safety
    ///
    /// `pointer` is NULL or points at a structure of the size that its first field says.
    unsafe fn read(pointer: *const Self) -> Result<Self, Failure> {
        if pointer.is_null() {
            return Err(Failure::invalid(format!("{} is NULL", Self::NAME)));
        }
        // C compilers for 32-bit Windows give structures on the stack no more than this, whatever
        // is in them.
        if !pointer.cast::<u32>().is_aligned() {
            return Err(Failure::invalid(format!("{} is not aligned", Self::NAME)));
        }
        let mut value = Self::DEFAULT;
        // SAFETY: the size is the first field of every input. It was checked to be at most the
        // size of `value`, and what the caller leaves out keeps its default.
        unsafe {
            let size = pointer.cast::<u32>().read() as usize;
            if !(Self::FIRST..=size_of::<Self>()).contains(&size) {
                return Err(Failure::invalid(format!(
                    "struct_size of {} is {size}, not {}",
                    Self::NAME,
                    size_of::<Self>()
                )));
            }
            std::ptr::copy_nonoverlapping(
                pointer.cast::<u8>(),
                (&raw mut value).cast::<u8>(),
                size,
            );
        }
        Ok(value)
    }
}

macro_rules! input {
    ($name:ident, $default:expr) => {
        impl Input for $name {
            const NAME: &'static str = stringify!($name);
            const DEFAULT: Self = $default;
        }
    };
}

const fn size<T>() -> u32 {
    size_of::<T>() as u32
}

input!(
    openwarband_options,
    openwarband_options {
        struct_size: size::<Self>(),
        api: OPENWARBAND_API_VULKAN,
        adapter: OPENWARBAND_ADAPTER_DEFAULT,
        adapter_name: std::ptr::null(),
        adapter_luid: 0,
        anisotropy: 16,
        validation: 0,
        steady: 0,
        reserved: 0,
    }
);
input!(
    openwarband_mesh_data,
    openwarband_mesh_data {
        struct_size: size::<Self>(),
        vertex_size: size::<openwarband_vertex>(),
        vertices: std::ptr::null(),
        indices: std::ptr::null(),
        vertex_count: 0,
        index_count: 0,
        index_size: 2,
        dynamic: 0,
    }
);
input!(
    openwarband_texture_data,
    openwarband_texture_data {
        struct_size: size::<Self>(),
        source: OPENWARBAND_TEXTURE_FILE,
        usage: OPENWARBAND_USE_COLOR,
        format: OPENWARBAND_PIXELS_RGBA8,
        path: std::ptr::null(),
        data: std::ptr::null(),
        data_size: 0,
        width: 0,
        height: 0,
        levels: std::ptr::null(),
        level_count: 0,
    }
);
input!(
    openwarband_material_data,
    openwarband_material_data {
        struct_size: size::<Self>(),
        base_color: 0,
        normal: 0,
        specular: 0,
        color: [1.0; 4],
        reflectance: [0.04; 3],
        reflectance_limit: 1.0,
        roughness: 0.8,
        alpha: OPENWARBAND_ALPHA_OPAQUE,
        cutoff: 0.5,
        unlit: 0,
        two_sided: 0,
        writes_depth: 0,
        casts_shadow: 1,
        cover: openwarband_cover {
            mask: 0,
            mask_scale: [1.0; 2],
            mask_offset: [0.0; 2],
            surfaces: [openwarband_cover_surface {
                base_color: 0,
                normal: 0,
                color: [1.0; 3],
                repeat: 1.0,
            }; 3],
        },
        ignores_shadows: 0,
        metal: [0.0; 3],
        metal_share: 0.0,
    }
);
input!(
    openwarband_target_data,
    openwarband_target_data {
        struct_size: size::<Self>(),
        width: 0,
        height: 0,
        format: OPENWARBAND_TARGET_RGBA8,
        shared: 0,
    }
);
input!(
    openwarband_frame,
    openwarband_frame {
        struct_size: size::<Self>(),
        index: 0,
        time: 0.0,
        camera: openwarband_camera {
            position: [0.0; 3],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            forward: [0.0, 1.0, 0.0],
            left_edge: -0.1,
            right_edge: 0.1,
            bottom_edge: -0.1,
            top_edge: 0.1,
            near_plane: 0.1,
            far_plane: 1000.0,
        },
        sky: [0.0; 3],
        ground: [0.0; 3],
        sky_map: openwarband_sky_map { texture: 0, strength: [1.0; 3], turn: 0.0, visible: 1 },
        fog_color: [0.0; 3],
        fog_density: 0.0,
        background: [0.0, 0.0, 0.0, 1.0],
        exposure: 1.0,
        tone_curve: OPENWARBAND_TONE_NEUTRAL,
        effects: openwarband_effects {
            normal_maps: 1,
            specular: 1,
            shadows: 1,
            ambient_occlusion: 1,
            temporal_antialiasing: 1,
            shadow_settings: openwarband_shadows {
                distance: 80.0,
                cascades: 4,
                resolution: 2048,
                split: 0.8,
                softness: 0.02,
            },
            occlusion_radius: 0.6,
            occlusion_strength: 1.0,
        },
        order: OPENWARBAND_ORDER_FAR_TO_NEAR,
        light_count: 0,
        joint_count: 0,
        draw_count: 0,
        draw_size: size::<openwarband_draw>(),
        lights: std::ptr::null(),
        joints: std::ptr::null(),
        draws: std::ptr::null(),
        previous_transforms: std::ptr::null(),
        previous_joints: std::ptr::null(),
        sky_light: [-1.0; 3],
        occlusion_culling: 0,
        bloom_strength: 0.0,
        bloom_spread: 2.0,
        contrast: 1.0,
        saturation: 1.0,
        white: 0.0,
        adaptation: 0,
        adaptation_dark: -6.5,
        adaptation_bright: -1.0,
        adaptation_seconds: 0.4,
        reserved: 0,
    }
);

/// Structures that are passed through in whole arrays have the same fields in the same places.
macro_rules! same_layout {
    ($c:ident = $rust:ident { $($a:ident = $b:ident),* }) => {
        const _: () = {
            assert!(size_of::<$c>() == size_of::<$rust>());
            assert!(align_of::<$c>() == align_of::<$rust>());
            $(assert!(std::mem::offset_of!($c, $a) == std::mem::offset_of!($rust, $b));)*
        };
    };
}
same_layout!(openwarband_affine = Affine {});
same_layout!(openwarband_vertex = Vertex {
    position = position,
    normal = normal,
    tangent = tangent,
    uv = uv,
    color = color,
    joints = joints,
    weights = weights
});
same_layout!(openwarband_draw = Draw {
    mesh = mesh,
    material = material,
    transform = transform,
    color = color,
    first_joint = joints,
    uv_offset = uv_offset
});

/// Borrows an array from the caller. NULL will do for an empty one.
///
/// # Safety
///
/// `pointer` is NULL or points at `count` valid items that stay unchanged for as long as the
/// caller's function runs.
pub(crate) unsafe fn array<'a, T>(
    pointer: *const T,
    count: u32,
    name: &str,
) -> Result<&'a [T], Failure> {
    // Callers cannot be asked for more: see `Input::read`.
    const { assert!(align_of::<T>() <= align_of::<*const T>()) };
    if count == 0 {
        return Ok(&[]);
    }
    if pointer.is_null() {
        return Err(Failure::invalid(format!("{name} is NULL")));
    }
    let length = (count as usize).checked_mul(size_of::<T>());
    if !pointer.is_aligned() || length.is_none_or(|length| length > isize::MAX as usize) {
        return Err(Failure::invalid(format!("{name} is not aligned, or too long")));
    }
    // SAFETY: checked above, and as the caller promises.
    Ok(unsafe { std::slice::from_raw_parts(pointer, count as usize) })
}

/// # Safety
///
/// As for `array`.
pub(crate) unsafe fn bytes<'a>(
    pointer: *const c_void,
    size: u64,
    name: &str,
) -> Result<&'a [u8], Failure> {
    let length = usize::try_from(size).ok().filter(|&length| length <= isize::MAX as usize);
    let length = length.ok_or_else(|| Failure::invalid(format!("{name} is too long")))?;
    if pointer.is_null() {
        return Err(Failure::invalid(format!("{name} is NULL")));
    }
    // SAFETY: checked above, and as the caller promises.
    Ok(unsafe { std::slice::from_raw_parts(pointer.cast(), length) })
}

/// # Safety
///
/// `pointer` is NULL or points at text that ends with a 0.
pub(crate) unsafe fn text<'a>(pointer: *const c_char, name: &str) -> Result<&'a str, Failure> {
    if pointer.is_null() {
        return Err(Failure::invalid(format!("{name} is NULL")));
    }
    // SAFETY: as the caller promises.
    let text = unsafe { std::ffi::CStr::from_ptr(pointer) };
    text.to_str().map_err(|_| Failure::invalid(format!("{name} is not UTF-8")))
}

/// Text in a field of fixed length, cut off if need be, with a 0 at the end.
pub(crate) fn write_text<const N: usize>(text: &str) -> [c_char; N] {
    let mut length = text.len().min(N - 1);
    while !text.is_char_boundary(length) {
        length -= 1;
    }
    let mut out = [0; N];
    for (to, from) in out.iter_mut().zip(&text.as_bytes()[..length]) {
        *to = *from as c_char;
    }
    out
}

fn unknown<T>(what: &str, value: u32) -> Result<T, Failure> {
    Err(Failure::invalid(format!("{what} {value} is not known")))
}

pub(crate) fn api(value: u32) -> Result<Api, Failure> {
    match value {
        OPENWARBAND_API_VULKAN => Ok(Api::Vulkan),
        OPENWARBAND_API_D3D11 => Ok(Api::Direct3d11),
        other => unknown("api", other),
    }
}

pub(crate) fn usage(value: u32) -> Result<TextureUse, Failure> {
    match value {
        OPENWARBAND_USE_COLOR => Ok(TextureUse::Color),
        OPENWARBAND_USE_DATA => Ok(TextureUse::Data),
        other => unknown("usage", other),
    }
}

pub(crate) fn pixels(value: u32) -> Result<PixelFormat, Failure> {
    match value {
        OPENWARBAND_PIXELS_RGBA8 => Ok(PixelFormat::Rgba8),
        OPENWARBAND_PIXELS_BC1 => Ok(PixelFormat::Bc1),
        OPENWARBAND_PIXELS_BC2 => Ok(PixelFormat::Bc2),
        OPENWARBAND_PIXELS_BC3 => Ok(PixelFormat::Bc3),
        OPENWARBAND_PIXELS_RGBA16F => Ok(PixelFormat::Rgba16Float),
        other => unknown("pixel format", other),
    }
}

pub(crate) fn layer(value: u32) -> Result<Layer, Failure> {
    match value {
        OPENWARBAND_LAYER_PICTURE => Ok(Layer::Picture),
        OPENWARBAND_LAYER_DEPTH => Ok(Layer::Depth),
        OPENWARBAND_LAYER_MOTION => Ok(Layer::Motion),
        OPENWARBAND_LAYER_AMBIENT_OCCLUSION => Ok(Layer::AmbientOcclusion),
        other => unknown("layer", other),
    }
}

/// # Safety
///
/// `adapter_name` is NULL or points at text.
pub(crate) unsafe fn options(options: &openwarband_options) -> Result<DeviceOptions, Failure> {
    let adapter = match options.adapter {
        OPENWARBAND_ADAPTER_DEFAULT => AdapterChoice::Default,
        // SAFETY: as the caller promises.
        OPENWARBAND_ADAPTER_NAMED => {
            AdapterChoice::Named(unsafe { text(options.adapter_name, "adapter_name")? }.into())
        }
        OPENWARBAND_ADAPTER_LUID => AdapterChoice::Luid(options.adapter_luid),
        OPENWARBAND_ADAPTER_SOFTWARE => AdapterChoice::Software,
        other => return unknown("adapter", other),
    };
    Ok(DeviceOptions {
        api: api(options.api)?,
        adapter,
        validation: options.validation != 0,
        anisotropy: options.anisotropy.clamp(1, 16) as u8,
        steady: options.steady != 0,
    })
}

pub(crate) fn adapter(adapter: &Adapter) -> openwarband_adapter {
    openwarband_adapter {
        name: write_text(&adapter.name),
        version: write_text(&adapter.version),
        driver: write_text(&adapter.driver),
        luid: adapter.luid.unwrap_or_default(),
        api: match adapter.api {
            Api::Vulkan => OPENWARBAND_API_VULKAN,
            Api::Direct3d11 => OPENWARBAND_API_D3D11,
        },
        validation: adapter.validation.into(),
        ray_query: adapter.capabilities.ray_query.into(),
        mesh_shader: adapter.capabilities.mesh_shader.into(),
        draw_indirect_count: adapter.capabilities.draw_indirect_count.into(),
    }
}

pub(crate) fn material(data: &openwarband_material_data) -> Result<Material, Failure> {
    let texture = |id: openwarband_texture| (id != 0).then_some(TextureId(id));
    let surface = |data: openwarband_cover_surface| {
        Some(CoverSurface {
            base_color: texture(data.base_color)?,
            normal: texture(data.normal),
            color: data.color,
            repeat: data.repeat,
        })
    };
    let cover = &data.cover;
    Ok(Material {
        base_color: texture(data.base_color),
        normal: texture(data.normal),
        specular: texture(data.specular),
        color: data.color,
        reflectance: data.reflectance,
        reflectance_limit: data.reflectance_limit,
        roughness: data.roughness,
        alpha: match data.alpha {
            OPENWARBAND_ALPHA_OPAQUE => Alpha::Opaque,
            OPENWARBAND_ALPHA_MASK => Alpha::Mask(data.cutoff),
            OPENWARBAND_ALPHA_BLEND => Alpha::Blend,
            OPENWARBAND_ALPHA_ADD => Alpha::Add,
            OPENWARBAND_ALPHA_MULTIPLY => Alpha::Multiply,
            other => return unknown("alpha", other),
        },
        unlit: data.unlit != 0,
        two_sided: data.two_sided != 0,
        writes_depth: data.writes_depth != 0,
        casts_shadow: data.casts_shadow != 0,
        cover: texture(cover.mask).map(|mask| Cover {
            mask,
            mask_scale: cover.mask_scale,
            mask_offset: cover.mask_offset,
            surfaces: cover.surfaces.map(surface),
        }),
        receives_shadow: data.ignores_shadows == 0,
        metal: (data.metal_share != 0.0)
            .then_some(Metal { color: data.metal, share: data.metal_share }),
        // What this interface has no words for yet.
        ..Material::default()
    })
}

pub(crate) fn target(data: &openwarband_target_data) -> Result<TargetDesc, Failure> {
    Ok(TargetDesc {
        size: [data.width, data.height],
        format: match data.format {
            OPENWARBAND_TARGET_RGBA8 => TargetFormat::Rgba8,
            OPENWARBAND_TARGET_BGRA8 => TargetFormat::Bgra8,
            OPENWARBAND_TARGET_RGBA16F => TargetFormat::Rgba16Float,
            other => return unknown("target format", other),
        },
        shared: data.shared != 0,
    })
}

pub(crate) fn lights(lights: &[openwarband_light]) -> Result<Vec<Light>, Failure> {
    let light = |light: &openwarband_light| {
        Ok(Light {
            kind: match light.kind {
                OPENWARBAND_LIGHT_DIRECTIONAL => LightKind::Directional,
                OPENWARBAND_LIGHT_POINT => LightKind::Point,
                other => return unknown("light", other),
            },
            place: light.place,
            color: light.color,
            range: light.range,
            casts_shadow: light.casts_shadow != 0,
        })
    };
    lights.iter().map(light).collect()
}

/// # Safety
///
/// The arrays of the frame are as long as their counts say.
pub(crate) unsafe fn frame<'a>(
    frame: &openwarband_frame,
    lights: &'a [Light],
) -> Result<Frame<'a>, Failure> {
    if frame.draw_size as usize != size_of::<openwarband_draw>() {
        return Err(Failure::invalid("draw_size is not sizeof(openwarband_draw)"));
    }
    // SAFETY: as the caller promises. `same_layout` lets the arrays pass as the renderer's own.
    let (joints, draws, previous) = unsafe {
        let affines = |pointer: *const openwarband_affine, count, name| {
            array(pointer.cast::<Affine>(), count, name)
        };
        let previous = match frame.previous_transforms.is_null() {
            true => None,
            false => Some(Previous {
                transforms: affines(
                    frame.previous_transforms,
                    frame.draw_count,
                    "previous_transforms",
                )?,
                joints: affines(frame.previous_joints, frame.joint_count, "previous_joints")?,
            }),
        };
        (
            affines(frame.joints, frame.joint_count, "joints")?,
            array(frame.draws.cast::<Draw>(), frame.draw_count, "draws")?,
            previous,
        )
    };
    let openwarband_camera { position, right, up, forward, .. } = frame.camera;
    let effects = &frame.effects;
    let shadows = &effects.shadow_settings;
    Ok(Frame {
        camera: Camera {
            position,
            right,
            up,
            forward,
            left_edge: frame.camera.left_edge,
            right_edge: frame.camera.right_edge,
            bottom_edge: frame.camera.bottom_edge,
            top_edge: frame.camera.top_edge,
            near: frame.camera.near_plane,
            far: frame.camera.far_plane,
        },
        lights,
        sky: frame.sky,
        ground: frame.ground,
        sky_map: (frame.sky_map.texture != 0).then_some(SkyMap {
            texture: TextureId(frame.sky_map.texture),
            strength: frame.sky_map.strength,
            light: if frame.sky_light[0] < 0.0 { frame.sky_map.strength } else { frame.sky_light },
            turn: frame.sky_map.turn,
            visible: frame.sky_map.visible != 0,
        }),
        fog: Fog { color: frame.fog_color, density: frame.fog_density, ..Fog::default() },
        swell: Swell::default(),
        background: frame.background,
        time: frame.time,
        index: frame.index,
        effects: Effects {
            normal_maps: effects.normal_maps != 0,
            specular: effects.specular != 0,
            shadows: (effects.shadows != 0).then_some(Shadows {
                distance: shadows.distance,
                cascades: shadows.cascades,
                resolution: shadows.resolution,
                split: shadows.split,
                softness: shadows.softness,
            }),
            ambient_occlusion: (effects.ambient_occlusion != 0).then_some(AmbientOcclusion {
                radius: effects.occlusion_radius,
                strength: effects.occlusion_strength,
            }),
            temporal_antialiasing: effects.temporal_antialiasing != 0,
            bloom: (frame.bloom_strength != 0.0)
                .then_some(Bloom { strength: frame.bloom_strength, spread: frame.bloom_spread }),
        },
        encoded: false,
        gloss: 1.0,
        sun_map: None,
        shades: None,
        crowd: None,
        mirror: None,
        visuals: None,
        output: Output {
            exposure: frame.exposure,
            tone_curve: match frame.tone_curve {
                OPENWARBAND_TONE_NONE => ToneCurve::None,
                OPENWARBAND_TONE_FILM => ToneCurve::Film,
                // What was not 0 meant this before there was a choice.
                _ => ToneCurve::Neutral,
            },
            white: if frame.white == 0.0 { f32::INFINITY } else { frame.white },
            contrast: frame.contrast,
            saturation: frame.saturation,
            develop: None,
            adaptation: (frame.adaptation != 0).then_some(Adaptation {
                dark: frame.adaptation_dark,
                bright: frame.adaptation_bright,
                seconds: frame.adaptation_seconds,
            }),
        },
        joints,
        draws,
        only_light: &[],
        values: &[],
        order: match frame.order {
            OPENWARBAND_ORDER_FAR_TO_NEAR => TransparentOrder::FarToNear,
            OPENWARBAND_ORDER_AS_GIVEN => TransparentOrder::AsGiven,
            other => return unknown("order", other),
        },
        occlusion_culling: frame.occlusion_culling != 0,
        previous,
    })
}

/// # Safety
///
/// `out` is NULL or points at a report whose size its first field says.
pub(crate) unsafe fn write_report(
    report: &Report,
    out: *mut openwarband_report,
) -> Result<(), Failure> {
    if out.is_null() {
        return Ok(());
    }
    let mut made = openwarband_report {
        struct_size: 0,
        draws: report.draws as u32,
        visible: report.visible as u32,
        joints: report.joints as u32,
        calls: report.passes.iter().map(|pass| pass.calls as u32).sum(),
        cpu: report.cpu.as_secs_f32() * 1000.0,
        waited: report.waited.as_secs_f32() * 1000.0,
        cascade_count: report.cascades.len() as u32,
        cascades: [openwarband_cascade {
            start: 0.0,
            end: 0.0,
            texel: 0.0,
            view_projection: [0.0; 16],
        }; 4],
    };
    for (to, from) in made.cascades.iter_mut().zip(&report.cascades) {
        to.start = from.start;
        to.end = from.end;
        to.texel = from.texel;
        to.view_projection.copy_from_slice(from.view_projection.as_flattened());
    }
    // SAFETY: as the caller promises. No more is written than the caller has room for.
    unsafe {
        let size = (out.cast::<u32>().read() as usize).min(size_of::<openwarband_report>());
        if size < size_of::<u32>() {
            return Err(Failure::invalid("struct_size of openwarband_report is not set"));
        }
        made.struct_size = size as u32;
        std::ptr::copy_nonoverlapping((&raw const made).cast::<u8>(), out.cast(), size);
    }
    Ok(())
}
