//! What the caller hands over: resources once, and a `Frame` for every image.

use crate::{CrowdFrame, Error, Result, Shades};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use std::path::Path;

macro_rules! handles {
    ($($(#[$doc:meta])* $name:ident)*) => {$(
        $(#[$doc])*
        #[repr(transparent)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u32);
    )*};
}
handles! {
    /// A function that an author wrote for surfaces.
    SurfaceId
    /// Rules for light that a program brings along.
    TechniqueId
    MeshId
    TextureId
    MaterialId
    /// An image that frames are drawn into.
    TargetId
    /// Steps of a pack that change the picture.
    VisualsId
    /// What the sun sees of a scene.
    SunMapId
}

/// Three rows of a transform for column vectors. The fourth number of a row is the translation.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Affine(pub [[f32; 4]; 3]);

impl Affine {
    pub const IDENTITY: Self =
        Self([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]);

    pub fn translation(&self) -> Vec3 {
        Vec3::from(self.0.map(|row| row[3]))
    }
}

impl From<glam::Affine3A> for Affine {
    fn from(m: glam::Affine3A) -> Self {
        let rows = Mat4::from(m).transpose().to_cols_array_2d();
        Self([rows[0], rows[1], rows[2]])
    }
}

impl From<Affine> for glam::Affine3A {
    fn from(Affine([x, y, z]): Affine) -> Self {
        Self::from_mat4(Mat4::from_cols_array_2d(&[x, y, z, [0.0, 0.0, 0.0, 1.0]]).transpose())
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// xyz along increasing u. w is the sign that makes `cross(normal, tangent) * w` point
    /// towards increasing v. All zero leaves normal maps out.
    pub tangent: [f32; 4],
    /// Origin at the top left of the image.
    pub uv: [f32; 2],
    /// sRGB with linear alpha.
    pub color: [u8; 4],
    /// Indices into the joints of the draw.
    pub joints: [u16; 4],
    /// All zero for a mesh without a skeleton.
    pub weights: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub enum Indices<'a> {
    U16(&'a [u16]),
    U32(&'a [u32]),
}

/// Triangles, counter-clockwise seen from the front.
#[derive(Clone, Copy, Debug)]
pub struct MeshData<'a> {
    pub vertices: &'a [Vertex],
    pub indices: Indices<'a>,
    /// Vertices will be replaced with `Renderer::update_mesh`.
    pub dynamic: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum TextureSource<'a> {
    /// Path of a DDS file.
    File(&'a Path),
    /// Contents of a DDS file.
    Dds(&'a [u8]),
    /// Tightly packed rows, or blocks, per mip level.
    Pixels { size: [u32; 2], format: crate::PixelFormat, levels: &'a [&'a [u8]] },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureUse {
    /// sRGB colour.
    Color,
    /// Numbers, such as normals.
    Data,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alpha {
    Opaque,
    /// Leaves out pixels with less alpha than this.
    Mask(f32),
    /// Covers what is behind it by its alpha. If it writes depth, only what covers at least half does:
    /// something seen through the rest, such as dust behind the edge of a leaf, is not hidden.
    Blend,
    /// Adds its colour, scaled by alpha, to what is behind it. Mirrors nothing.
    Add,
    /// Multiplies what is behind it with its colour, as far as alpha says. Takes no light.
    Multiply,
}

impl Alpha {
    /// Drawn after the opaque surfaces, over them.
    pub(crate) fn transparent(self) -> bool {
        matches!(self, Self::Blend | Self::Add | Self::Multiply)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub base_color: Option<TextureId>,
    /// Tangent space, green towards increasing v. Red, green and blue, or alpha and green with
    /// nothing in blue, as DXT5 is often used.
    pub normal: Option<TextureId>,
    /// What the slope that `normal` has along u and along v is multiplied with. 2 is twice as steep, and
    /// -1 along v is for images whose green points up.
    pub normal_scale: [f32; 2],
    /// Red is the share of ambient light that arrives.
    pub occlusion: Option<TextureId>,
    /// How much `occlusion` counts, from 0 to 1.
    pub occlusion_strength: f32,
    /// Linear light that the surface gives off, multiplied with its texture. May exceed 1.
    pub emission: [f32; 3],
    pub emission_map: Option<TextureId>,
    /// How `specular` is read, and what the surface is made of.
    pub finish: Finish,
    /// Unless [`Finish`] says something else, multiplied with `reflectance`. For a surface with a part that is metal, red, green and blue go to
    /// that part instead, and alpha is multiplied with its share.
    pub specular: Option<TextureId>,
    /// Linear, multiplied with the texture.
    pub color: [f32; 4],
    /// Share of light reflected straight back, per colour. About 0.04 for anything but metal.
    pub reflectance: [f32; 3],
    /// The part of the surface that is metal. What it reflects also takes the colour of the vertices
    /// and of the draw, which `reflectance` does not.
    pub metal: Option<Metal>,
    /// Most that the product of `reflectance` and `specular` may come to in any colour. Steel
    /// reflects about 0.6 and silver 0.95.
    pub reflectance_limit: f32,
    /// From 0 for a mirror to 1. The square of it is the width of the GGX distribution.
    pub roughness: f32,
    pub alpha: Alpha,
    /// Leaves out pixels of a surface that blends if they have less alpha than this. Those with none
    /// are always left out.
    pub margin: f32,
    /// Shows its colour as it is, without light or shadow.
    pub unlit: bool,
    pub two_sided: bool,
    /// For transparent surfaces: hide what is drawn behind them later. Opaque ones always do.
    pub writes_depth: bool,
    /// Transparent surfaces only do if they blend and write depth, where they cover by half.
    pub casts_shadow: bool,
    /// Without it, the surface is as bright in the shadow of others as in the sun.
    pub receives_shadow: bool,
    /// A function that an author wrote for it. It works on everything but surfaces that multiply.
    pub surface: Option<SurfaceId>,
    /// What lies over the surface in places, such as a path on grass.
    pub cover: Option<Cover>,
    /// Works out the light of the surface by rules of its own.
    pub technique: Option<Technique>,
}

/// Rules for light that a program brings along, see [`TechniqueCode`](crate::TechniqueCode). It gets the
/// textures and numbers of the material, and decides itself what they mean.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Technique {
    pub id: TechniqueId,
    /// Two more textures, for materials without a cover.
    pub second: Option<TextureId>,
    pub around: Option<TextureId>,
    /// Colour of the highlight, and the power that makes it narrow.
    pub gloss: [f32; 3],
    pub power: f32,
    /// Draw it after everything that covers what is behind it. It can then read what the picture has so far, how
    /// far away that is, and what [`Frame::mirror`] shows. Water does.
    pub after: bool,
}

/// What decides how a surface shines, point by point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Finish {
    /// `reflectance`, `metal` and `roughness`, as they and `specular` describe it.
    #[default]
    Plain,
    /// As glTF describes it. The surface reflects `reflectance` where it is no metal. Where it is, it
    /// reflects its own colour, and nothing else comes back from it. The number is the share of metal.
    /// Green of `specular` is multiplied with `roughness`, and blue with that share. `metal` is left out.
    Metallic(f32),
    /// Alpha of `specular` is multiplied with what `roughness` is short of 1.
    Glossy,
}

/// Metal has no colour but that of what it reflects. So the `color` of its material is black, or as far
/// from black as there is something else between the metal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metal {
    /// Share of light reflected straight back, per colour.
    pub color: [f32; 3],
    /// How much of the surface is metal, from 0 to 1. The rest has the `reflectance` of the material.
    pub share: f32,
}

/// Up to three surfaces over that of a material. A mask says how much there is of each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cover {
    /// Red is the first surface, green the second, blue the third. A later one lies over an earlier
    /// one. The edge of the image goes on beyond it.
    pub mask: TextureId,
    /// From the mesh's texture coordinates to those of the mask: multiplied, then added.
    pub mask_scale: [f32; 2],
    pub mask_offset: [f32; 2],
    pub surfaces: [Option<CoverSurface>; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverSurface {
    pub base_color: TextureId,
    pub normal: Option<TextureId>,
    /// Linear, multiplied with the texture.
    pub color: [f32; 3],
    /// Times that its textures repeat while those of the material repeat once.
    pub repeat: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            base_color: None,
            normal: None,
            normal_scale: [1.0; 2],
            occlusion: None,
            occlusion_strength: 1.0,
            emission: [0.0; 3],
            emission_map: None,
            finish: Finish::Plain,
            specular: None,
            color: [1.0; 4],
            reflectance: [0.04; 3],
            metal: None,
            reflectance_limit: 1.0,
            roughness: 0.8,
            alpha: Alpha::Opaque,
            margin: 0.0,
            unlit: false,
            two_sided: false,
            writes_depth: false,
            casts_shadow: true,
            receives_shadow: true,
            surface: None,
            cover: None,
            technique: None,
        }
    }
}

/// Reflectance and roughness for a surface described by a classic highlight, `color * cos^exponent`
/// of the angle between the normal and the half vector, next to a diffuse term `albedo * cos`.
///
/// The roughness gives the GGX distribution the peak of a normalised `cos^exponent`. The
/// reflectance makes the surface send back as much light, seen from straight above and summed over
/// all directions of the light, as the highlight does.
pub fn from_highlight(exponent: f32, color: [f32; 3]) -> ([f32; 3], f32) {
    let exponent = exponent.max(0.0);
    let energy = 8.0 / (exponent + 2.0) * (1.0 - 0.5f32.powf(exponent * 0.5 + 1.0));
    let alpha = (2.0 / (exponent + 2.0)).sqrt();
    // What the masking between microfacets holds back, fitted to the integral of the model.
    let lost = alpha * alpha * (1.77 - 1.085 * alpha);
    (color.map(|c| c * energy / (1.0 - lost)), alpha.sqrt())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetFormat {
    /// Display colour, sRGB encoded.
    Rgba8,
    /// As `Rgba8` with red and blue swapped.
    Bgra8,
    /// Linear radiance, without exposure or tone curve.
    Rgba16Float,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetDesc {
    pub size: [u32; 2],
    pub format: TargetFormat,
    /// Other devices can open the image by its handle. Direct3D 11 only.
    pub shared: bool,
}

/// Right-handed. The six distances describe the frustum as seen at the near plane, so it may be
/// off-centre.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub position: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub left_edge: f32,
    pub right_edge: f32,
    pub bottom_edge: f32,
    pub top_edge: f32,
    pub near: f32,
    pub far: f32,
}

impl Camera {
    /// Looks at a point, with Z up and a vertical field of view in radians.
    pub fn look_at(eye: Vec3, target: Vec3, fov: f32, aspect: f32, near: f32, far: f32) -> Self {
        let forward = (target - eye).normalize_or(Vec3::Y);
        let right = forward.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
        let top = near * (fov * 0.5).tan();
        Self {
            position: eye.into(),
            right: right.into(),
            up: right.cross(forward).into(),
            forward: forward.into(),
            left_edge: -top * aspect,
            right_edge: top * aspect,
            bottom_edge: -top,
            top_edge: top,
            near,
            far,
        }
    }

    /// What the camera sees in a level mirror. The picture is upside down, so that triangles face the same way.
    pub(crate) fn mirrored(&self, height: f32) -> Self {
        let turned = |[x, y, z]: [f32; 3]| [x, y, -z];
        let [x, y, z] = self.position;
        Self {
            position: [x, y, 2.0 * height - z],
            right: turned(self.right),
            forward: turned(self.forward),
            up: turned(self.up).map(|c| -c),
            bottom_edge: -self.top_edge,
            top_edge: -self.bottom_edge,
            ..*self
        }
    }

    /// The same as `view_projection`, with what lies below a height cut off. Lengyel, "Oblique View Frustum Depth
    /// Projection and Clipping", 2005.
    pub(crate) fn above(&self, height: f32) -> Result<Mat4> {
        let view = self.view_projection()?;
        let [right, up, forward] = [self.right, self.up, self.forward].map(Vec3::from);
        let corner = |x: f32, y: f32| (forward + (right * x + up * y) / self.near).z;
        let corners = [
            corner(self.left_edge, self.top_edge),
            corner(self.right_edge, self.top_edge),
            corner(self.left_edge, self.bottom_edge),
            corner(self.right_edge, self.bottom_edge),
        ];
        // At the plane depth is 1, and far away along the steepest way up it comes down to 0.
        let steepest = corners.into_iter().fold(1e-3, f32::max);
        let plane = Vec4::new(0.0, 0.0, 1.0, -height) / steepest;
        let rows = view.transpose();
        let depth = rows.w_axis - plane;
        Ok(Mat4::from_cols(rows.x_axis, rows.y_axis, depth, rows.w_axis).transpose())
    }

    /// World to clip space, with depth 1 at the near plane and 0 at the far plane.
    pub(crate) fn view_projection(&self) -> Result<Mat4> {
        let Self {
            left_edge: l, right_edge: r, bottom_edge: b, top_edge: t, near: n, far: f, ..
        } = *self;
        if !(n > 0.0 && f > n && f.is_finite() && r > l && t > b) {
            return Err(Error::Invalid(format!("camera frustum {self:?}")));
        }
        let [x, y, z] = [self.right, self.up, self.forward].map(Vec3::from);
        let position = Vec3::from(self.position);
        let row = |axis: Vec3| axis.extend(-axis.dot(position));
        let view = Mat4::from_cols(row(x), row(y), row(-z), Vec4::W).transpose();
        let projection = Mat4::from_cols(
            Vec4::new(2.0 * n / (r - l), 0.0, 0.0, 0.0),
            Vec4::new(0.0, 2.0 * n / (t - b), 0.0, 0.0),
            Vec4::new((r + l) / (r - l), (t + b) / (t - b), n / (f - n), -1.0),
            Vec4::new(0.0, 0.0, f * n / (f - n), 0.0),
        );
        let matrix = projection * view;
        if !matrix.is_finite() {
            return Err(Error::Invalid(format!("camera {self:?}")));
        }
        Ok(matrix)
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightKind {
    /// `place` points towards the light, `color` is irradiance.
    Directional = 0,
    /// `place` is the position, `color` is intensity.
    Point = 1,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub kind: LightKind,
    pub place: [f32; 3],
    pub color: [f32; 3],
    /// Distance in metres at which a point light has faded out.
    pub range: f32,
    /// Used for the first directional light that asks for it. Of the point lights that do, those that matter most
    /// cast some in frames with [`Visuals::lamps`].
    pub casts_shadow: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fog {
    pub color: [f32; 3],
    /// Per metre. The share of light that gets through is `exp(-density * distance)`.
    pub density: f32,
    pub low: LowFog,
}

/// Fog that is thicker near the ground.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LowFog {
    /// The height below which it begins, and how far below that it is as thick as it gets, in metres.
    pub base: f32,
    pub depth: f32,
    /// How much thicker than above it is there: with 1, twice as thick. With 0, it is the same everywhere.
    pub more: f32,
}

/// Waves that all run the same way over a level water. The one who draws them moves the water itself; this is for the
/// light on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Swell {
    /// Where they run, as long as so many radians of a wave are in a metre.
    pub runs: [f32; 2],
    /// Radians by which they have gone on.
    pub gone: f32,
    /// How steep they are where they are steepest. With 0, the water is level.
    pub slope: f32,
}

/// Steps between the scene and the target. `Rgba16Float` targets skip all of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub exposure: f32,
    pub tone_curve: ToneCurve,
    /// The light that [`ToneCurve::Film`] shows as white. With infinity, nothing gets all the way.
    pub white: f32,
    /// Above 1, what is brighter than middle grey gets brighter, and what is darker gets darker.
    pub contrast: f32,
    /// 0 for grey, and above 1 for stronger colours.
    pub saturation: f32,
    /// An eye that gets used to dark and to bright places. Without it, the exposure stays.
    pub adaptation: Option<Adaptation>,
    /// Glow, exposure and curve as Warband has them. It takes the place of everything above and of
    /// [`Effects::bloom`].
    pub develop: Option<Develop>,
}

/// How Warband turns light into a picture. `postfx.txt` has these numbers, under the names that
/// `module_postfx.py` gives them. The default changes nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Develop {
    /// 0 cuts bright light off, 1 to 3 are three curves that bend it.
    pub curve: u32,
    /// `HDRRange`
    pub range: f32,
    /// `HDRExposureScaler`, `LuminanceAverageScaler` and `LuminanceMaxScaler`
    pub exposure: f32,
    pub mean: f32,
    pub most: f32,
    /// `BrightpassTreshold` and `BrightpassPostPower`
    pub threshold: f32,
    pub power: f32,
    /// `BlurStrenght` and `BlurAmount`
    pub strength: f32,
    pub amount: f32,
    /// Get used to how bright the picture is.
    pub adapts: bool,
}

impl Develop {
    /// By how much light is multiplied for an eye that does not adapt.
    pub fn steady(self) -> f32 {
        // The numbers of `develop.wgsl`.
        let [middle, fixed, least, most] = [0.85, 0.5, 0.15, 3.0];
        (middle / (1e-5 + fixed * self.mean) * self.exposure).clamp(least, most)
    }
}

impl Default for Develop {
    fn default() -> Self {
        Self {
            curve: 0,
            range: 1.0,
            exposure: 1.0,
            // The brightness that counts without an eye that adapts is half of the middle.
            mean: 1.7,
            most: 1.0,
            threshold: 1.0,
            power: 1.0,
            strength: 1.0,
            amount: 0.0,
            adapts: false,
        }
    }
}

/// When and how fast an eye gets used to a place.
///
/// Brightness is counted in steps of twice as much light, after the exposure, with white at 0. As long
/// as the mean of a picture lies between `dark` and `bright`, nothing changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adaptation {
    pub dark: f32,
    pub bright: f32,
    /// Seconds after which a third of the way to a brighter place is left. To a darker one it takes
    /// three times as long.
    pub seconds: f32,
}

impl Default for Adaptation {
    fn default() -> Self {
        Self { dark: -6.5, bright: -1.0, seconds: 0.4 }
    }
}

/// How light that is brighter than a display can show is brought into its range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToneCurve {
    /// Cut off.
    None,
    /// Khronos PBR Neutral. Colours stay as they are up to the brightest ones.
    #[default]
    Neutral,
    /// `x / (1 + x)` for each colour, or `x * (1 + x / white²) / (1 + x)`. Bright colours turn pale, as
    /// on film.
    Film,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            exposure: 1.0,
            tone_curve: ToneCurve::Neutral,
            white: f32::INFINITY,
            contrast: 1.0,
            saturation: 1.0,
            adaptation: None,
            develop: None,
        }
    }
}

/// A panorama of the sky, twice as wide as it is high. The middle of the image is towards +Y, and
/// its right half towards +X. The top row is straight up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyMap {
    pub texture: TextureId,
    /// Radiance of a white texel, as it is seen.
    pub strength: [f32; 3],
    /// Radiance of a white texel, as it lights the scene. The same as `strength` in nature.
    pub light: [f32; 3],
    /// Radians, counter-clockwise seen from above.
    pub turn: f32,
    /// Show it where nothing is drawn, in place of `Frame::background`.
    pub visible: bool,
}

/// Shadows of one directional light, in cascades that get coarser with distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadows {
    /// Metres from the camera.
    pub distance: f32,
    /// From 1 to 4.
    pub cascades: u32,
    /// Side of each cascade's depth map in texels.
    pub resolution: u32,
    /// 0 splits the distance evenly, 1 by a constant ratio.
    pub split: f32,
    /// Metres over which a shadow's edge fades. Coarse cascades fade over a few texels at least.
    pub softness: f32,
}

/// A map of everything in a box that stands still, as the sun sees it. It is drawn once, and then costs a frame nothing but
/// the look at it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunMapDesc {
    /// Towards the light.
    pub towards: [f32; 3],
    /// Two corners of the box. Nothing beyond it has a shadow on it.
    pub low: [f32; 3],
    pub high: [f32; 3],
    /// Texels along its edge.
    pub resolution: u32,
    /// Texels over which the edge of a shadow fades.
    pub softness: f32,
}

impl Default for Shadows {
    fn default() -> Self {
        Self { distance: 80.0, cascades: 4, resolution: 2048, split: 0.8, softness: 0.02 }
    }
}

/// Darkens ambient light where nearby surfaces are in its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmbientOcclusion {
    /// Metres within which a surface counts as nearby.
    pub radius: f32,
    /// 0 for no effect, 1 for the computed amount.
    pub strength: f32,
}

impl Default for AmbientOcclusion {
    fn default() -> Self {
        Self { radius: 0.6, strength: 1.0 }
    }
}

/// Parts of the picture that can be left out one by one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effects {
    pub normal_maps: bool,
    /// Highlights and reflections.
    pub specular: bool,
    pub shadows: Option<Shadows>,
    pub ambient_occlusion: Option<AmbientOcclusion>,
    /// Needs `Frame::previous`, and is off for frames without it.
    pub temporal_antialiasing: bool,
    pub bloom: Option<Bloom>,
}

/// Light that spreads around what is brighter than white after the exposure. Whatever has nothing
/// that bright near it stays as it is, to the last bit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bloom {
    /// The share of the light above white that is added around it.
    pub strength: f32,
    /// How much more of it goes far than near: 0 for a narrow rim, 1 for as much at every distance,
    /// 4 for a haze. It ends some twentieth of the height of the picture away.
    pub spread: f32,
}

impl Default for Bloom {
    fn default() -> Self {
        Self { strength: 0.25, spread: 2.0 }
    }
}

impl Effects {
    pub const NONE: Self = Self {
        normal_maps: false,
        specular: false,
        shadows: None,
        ambient_occlusion: None,
        temporal_antialiasing: false,
        bloom: None,
    };
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            normal_maps: true,
            specular: true,
            shadows: Some(Shadows::default()),
            ambient_occlusion: Some(AmbientOcclusion::default()),
            temporal_antialiasing: true,
            bloom: Some(Bloom::default()),
        }
    }
}

/// Shadows of point lights, for those that matter most in the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampShadows {
    /// Lamps that have some, up to [`MOST_LAMPS`](crate::MOST_LAMPS).
    pub count: u32,
    /// Texels along the edge of each of the six maps that a lamp has, from 64 to 2048.
    pub resolution: u32,
}

/// An effect of a pack: whether it runs, and the numbers of its values, one value after the other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectValues {
    pub on: bool,
    pub numbers: Vec<f32>,
}

/// What a frame has beyond what the caller asks of the engine itself: steps of a pack that change the picture, and
/// shadows of lamps.
#[derive(Clone, Copy, Debug, Default)]
pub struct Visuals<'a> {
    pub steps: Option<VisualsId>,
    /// One for each effect of the pack, in its order.
    pub effects: &'a [EffectValues],
    pub lamps: Option<LampShadows>,
    /// The most light that one lamp gives to a surface, where 1 is white. From half of it on, light comes near it ever
    /// more slowly. 0 for no limit.
    pub brightest: f32,
    /// So many of `Frame::draws`, from the first one on, never move. Shadows of lamps draw them once.
    pub still: usize,
    /// The scene is a room, for steps that want to know.
    pub room: bool,
}

/// Order of transparent draws. Opaque ones are always reordered to share state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransparentOrder {
    /// By the distance of the draws' origins, far to near.
    #[default]
    FarToNear,
    /// As they come in `Frame::draws`.
    AsGiven,
}

/// Where things were in the frame before. Leave it out for the first frame and after a cut. Both lists may be empty
/// if nothing smooths pictures and there are no visuals: then nobody asks.
#[derive(Clone, Copy, Debug)]
pub struct Previous<'a> {
    /// One for each of `Frame::draws`. The current one for something that has just appeared.
    pub transforms: &'a [Affine],
    /// One for each of `Frame::joints`.
    pub joints: &'a [Affine],
}

impl Previous<'_> {
    pub(crate) fn check(&self, frame: &Frame) -> Result<()> {
        let [own, all] =
            [[self.transforms.len(), self.joints.len()], [frame.draws.len(), frame.joints.len()]];
        if own == all {
            return Ok(());
        }
        Err(Error::Invalid(format!(
            "{} transforms and {} joints of the frame before, for {} draws and {} joints",
            own[0], own[1], all[0], all[1]
        )))
    }
}

/// Part of `Frame::joints`. A count of zero draws the mesh as it is.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JointRange {
    pub first: u32,
    pub count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draw {
    pub mesh: MeshId,
    pub material: MaterialId,
    pub transform: Affine,
    /// Linear, multiplied with the material and the vertex colour.
    pub color: [f32; 4],
    pub joints: JointRange,
    pub uv_offset: [f32; 2],
}

/// The values of a body whose material has a function of an author.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyValues<'a> {
    /// Position in [`Frame::draws`].
    pub draw: u32,
    /// From 0 to 1, for another start of its patterns.
    pub seed: f32,
    /// Seconds that have gone by in the game, now and in the frame before.
    pub time: [f32; 2],
    /// The numbers of all values, four to a group, as [`SurfaceFile::place`] has them.
    pub now: &'a [[f32; 4]],
    /// In the frame before. As many.
    pub before: &'a [[f32; 4]],
}

/// In [`Frame::only_light`], for draws that all point lights shine on.
pub const EVERY_LIGHT: u32 = u32::MAX;

/// Everything about one image. Colours are linear.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    pub camera: Camera,
    pub lights: &'a [Light],
    /// Ambient radiance from straight up and straight down.
    pub sky: [f32; 3],
    pub ground: [f32; 3],
    /// Adds its light to `sky` and `ground`.
    pub sky_map: Option<SkyMap>,
    pub fog: Fog,
    pub swell: Swell,
    pub background: [f32; 4],
    /// Seconds. Nothing in the library reads a clock.
    pub time: f32,
    /// Goes up by one from frame to frame. Picks the sample of temporal antialiasing.
    pub index: u32,
    pub effects: Effects,
    pub output: Output,
    /// Mix, add and multiply the numbers of the picture, which are light to the power of 1 / 2.2, and not
    /// light. Fog, glass, smoke and flames of older games look right only like this.
    pub encoded: bool,
    /// Factor of the highlights of materials with a [`Technique`].
    pub gloss: f32,
    /// Height of a level mirror, such as water. What stands above it is drawn a second time, as it is seen in the
    /// mirror, if a material that is drawn [after](Technique::after) the rest is in the view.
    pub mirror: Option<f32>,
    /// Joint matrices of every skeleton, from the mesh's bind pose to the skeleton's space.
    pub joints: &'a [Affine],
    pub draws: &'a [Draw],
    /// What the first directional light that casts shadows sees of the scene, in place of [`Effects::shadows`]. See
    /// [`Renderer::create_sun_map`](crate::Renderer::create_sun_map).
    pub sun_map: Option<SunMapId>,
    /// Shadows of people, on everything that is no person.
    pub shades: Option<Shades<'a>>,
    /// People whom others move, besides those among `draws`. See [`Renderer::add_member`](crate::Renderer::add_member).
    pub crowd: Option<CrowdFrame<'a>>,
    /// For each of `draws` the one point light that shines on it, as a position in `lights`, or
    /// [`EVERY_LIGHT`]. The rest get all if there are fewer than draws. This is for scenes of games that
    /// light large pieces by one lamp each, and look wrong with all of them.
    pub only_light: &'a [u32],
    /// Values of draws whose material has a function of an author, by rising `draw`. The others get those
    /// that the file starts with, and the time of the frame.
    pub values: &'a [BodyValues<'a>],
    pub order: TransparentOrder,
    pub previous: Option<Previous<'a>>,
    /// Without them, the picture is what it was before there were any, to the last bit. With them,
    /// [`Effects::ambient_occlusion`] is left out, since steps have better ones.
    pub visuals: Option<Visuals<'a>>,
    /// Leave out opaque draws that others hide. The graphics card finds them with the depth of the
    /// picture, which stays the same. This pays where walls or crowds hide much that is costly.
    pub occlusion_culling: bool,
}

impl Frame<'_> {
    /// An empty frame with black surroundings and every effect at its default.
    pub fn new(camera: Camera) -> Self {
        Self {
            camera,
            lights: &[],
            sky: [0.0; 3],
            ground: [0.0; 3],
            sky_map: None,
            fog: Fog::default(),
            swell: Swell::default(),
            background: [0.0, 0.0, 0.0, 1.0],
            time: 0.0,
            index: 0,
            effects: Effects::default(),
            output: Output::default(),
            encoded: false,
            gloss: 1.0,
            mirror: None,
            joints: &[],
            draws: &[],
            sun_map: None,
            shades: None,
            crowd: None,
            only_light: &[],
            values: &[],
            order: TransparentOrder::default(),
            previous: None,
            visuals: None,
            occlusion_culling: false,
        }
    }

    /// The same without anything that somebody else keeps for it: lights, draws and the like.
    pub fn bare(&self) -> Frame<'static> {
        Frame {
            sky: self.sky,
            ground: self.ground,
            sky_map: self.sky_map,
            fog: self.fog,
            swell: self.swell,
            background: self.background,
            time: self.time,
            index: self.index,
            effects: self.effects,
            output: self.output,
            encoded: self.encoded,
            gloss: self.gloss,
            mirror: self.mirror,
            sun_map: self.sun_map,
            order: self.order,
            occlusion_culling: self.occlusion_culling,
            ..Frame::new(self.camera)
        }
    }
}

/// Images that a frame leaves behind in its target. All but the first exist only while an effect
/// needs them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// The picture, in the target's format.
    Picture,
    /// One `f32`: 1 at the near plane, 0 at the far plane and where nothing is drawn.
    Depth,
    /// Two `f16`: how far a point has moved since the frame before, right and down, in shares of
    /// the picture's width and height.
    Motion,
    /// Four `u8`: the first is the share of ambient light that arrives.
    AmbientOcclusion,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(camera: &Camera, point: Vec3) -> Vec3 {
        camera.view_projection().unwrap().project_point3(point)
    }

    #[test]
    fn depth_is_one_at_the_near_plane_and_zero_at_the_far_plane() {
        let camera = Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 0.5, 100.0);
        assert!((project(&camera, Vec3::Y * 0.5).z - 1.0).abs() < 1e-6);
        assert!(project(&camera, Vec3::Y * 100.0).z.abs() < 1e-6);
    }

    #[test]
    fn right_and_up_in_the_world_are_right_and_up_in_the_image() {
        let camera = Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 0.5, 100.0);
        let point = project(&camera, Vec3::new(1.0, 10.0, 2.0));
        assert!(point.x > 0.0 && point.y > 0.0);
    }

    #[test]
    fn an_off_centre_frustum_puts_its_edges_at_the_edges() {
        let mut camera = Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 1.0, 100.0);
        (camera.left_edge, camera.right_edge) = (-0.2, 0.6);
        assert!((project(&camera, Vec3::new(-0.2, 1.0, 0.0)).x + 1.0).abs() < 1e-6);
        assert!((project(&camera, Vec3::new(6.0, 10.0, 0.0)).x - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_frustum_without_depth_is_an_error() {
        let camera = Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 1.0, 1.0);
        assert!(camera.view_projection().is_err());
    }
}
