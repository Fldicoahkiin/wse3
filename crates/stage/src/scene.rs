//! The JSON description of a picture.

use crate::air::Air;
use glam::Vec3;
use openwarband_assets::{Library, PictureEffect, Scene as Site, SceneChange};
use openwarband_render::{
    self as render, Camera, Fog, LightKind, LowFog, Output, TransparentOrder,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Scene {
    /// Folder name under Modules.
    pub module: String,
    /// Width and height in pixels.
    pub size: [u32; 2],
    pub camera: View,
    pub lights: Vec<LightSource>,
    /// Linear radiance from above and below.
    pub sky: [f32; 3],
    pub ground: [f32; 3],
    pub sky_map: Option<SkyMap>,
    pub fog_color: [f32; 3],
    /// Per metre.
    pub fog_density: f32,
    /// Mix the numbers of the picture and not light, as the game does. See `openwarband_render::Frame`.
    pub encoded: bool,
    /// Factor of the highlights of the game's materials.
    pub gloss: f32,
    /// Linear colour and coverage.
    pub background: [f32; 4],
    pub exposure: f32,
    pub tone_curve: ToneCurve,
    /// The light that the tone curve of film shows as white. Without it, nothing gets all the way.
    pub white: Option<f32>,
    /// Above 1, bright parts get brighter and dark ones darker.
    pub contrast: f32,
    /// 0 for grey, and above 1 for stronger colours.
    pub saturation: f32,
    /// Without it, the exposure stays as it is.
    pub adaptation: Option<Adaptation>,
    /// Glow, exposure and curve as the game has them. They take the place of the settings above and of
    /// `effects.bloom`.
    pub develop: Option<Develop>,
    pub effects: Effects,
    /// How far away things are before their coarser levels of detail take over: `character_detail` of the original, from
    /// 0 to 1. Without it, a place of the game has what the game starts with, and everything else is drawn in full.
    pub detail: Option<f32>,
    /// Leave out what others hide. The picture stays the same.
    pub occlusion_culling: bool,
    /// Draw transparent things in the order of the scene instead of far to near.
    pub keep_order: bool,
    /// Seconds. Moves every person who has no `progress`.
    pub time: f32,
    /// Side of a square floor around the origin, in metres. 0 leaves it out.
    pub floor: f32,
    pub people: Vec<Person>,
    pub props: Vec<Prop>,
    /// A place of the game with all that stands in it. It takes the place of the floor.
    pub place: Option<Place>,
    pub army: Option<Army>,
}

/// Soldiers of the module, each in gear that the table of troops allows and with an action of their
/// own.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Army {
    pub soldiers: u32,
    /// X and Y of the middle. Without it, the first entry point of the place, or the origin.
    pub position: Option<[f32; 2]>,
    /// Metres from one to the next.
    pub spacing: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Place {
    /// Name in scenes.txt.
    pub scene: String,
    /// From 0 to 23. Some lights burn only at night.
    pub hour: u32,
    /// From 0 for a clear sky to 100, as `set_global_cloud_amount` has them.
    pub clouds: u32,
    /// From 0 for clear air to 100, as `set_global_haze_amount` has it.
    pub haze: u32,
    /// Metres that fog lets one see, as `set_fog_distance` has them. It takes the place of haze.
    pub fog_distance: Option<f32>,
    /// Colour of the fog as red, green and blue of a picture. Without it, that of the sky.
    pub fog_color: Option<[f32; 3]>,
    /// Row of `skyboxes.txt`, as `set_skybox` has it. It takes the place of the hour and the clouds.
    pub sky: Option<usize>,
    /// Light of the sun, from the sky and from the ground, as `set_startup_sun_light` and its like have them.
    pub sun_light: Option<[f32; 3]>,
    pub ambient_light: Option<[f32; 3]>,
    pub ground_light: Option<[f32; 3]>,
    /// How much grass grows, compared with the game. 0 for none.
    pub grass: f32,
    /// How bright the lights of props are, compared with the game. 0 puts them out.
    pub lamps: f32,
    /// Waves, wind and low fog, as `scene_set_water_waves` and its like of WSE2 set them.
    pub air: Air,
    /// What scripts have changed about the scene, as `scene_set_water_level` and its like do.
    pub change: SceneChange,
}

impl Place {
    /// The scene as it is now.
    pub fn site(&self, library: &Library) -> openwarband_assets::Result<Site> {
        Ok(library.scene(&self.scene)?.changed(&self.change))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct View {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    /// Vertical field of view in degrees.
    pub fov: f32,
    pub near: f32,
    pub far: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum LightSource {
    /// `towards` points at the light. `color` is irradiance. The first one casts shadows, unless it says that it does not.
    Directional {
        towards: [f32; 3],
        color: [f32; 3],
        #[serde(default = "yes")]
        casts_shadow: bool,
    },
    /// `color` is intensity. The light fades out at `range` metres.
    Point { position: [f32; 3], color: [f32; 3], range: f32 },
}

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToneCurve {
    None,
    Neutral,
    /// Bright colours turn pale. Pictures of the game look like this.
    Film,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SkyMap {
    /// A sky mesh of the game, such as `skybox_clearday`.
    pub mesh: String,
    /// Radiance of a white texel, as it is seen.
    pub strength: [f32; 3],
    /// The same as it lights the scene. Without it, that of `strength`.
    pub light: Option<[f32; 3]>,
    /// Use the pair of images with a high range, if the game has one.
    pub high_range: bool,
    /// Degrees, counter-clockwise seen from above.
    pub turn: f32,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Effects {
    pub normal_maps: bool,
    pub specular: bool,
    pub shadows: Option<Shadows>,
    pub ambient_occlusion: Option<AmbientOcclusion>,
    /// Takes more than one frame to show.
    pub temporal_antialiasing: bool,
    pub bloom: Option<Bloom>,
}

/// How the game turns light into a picture. See `openwarband_render::Develop`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Develop {
    pub curve: u32,
    pub range: f32,
    pub exposure: f32,
    pub mean: f32,
    pub most: f32,
    pub threshold: f32,
    pub power: f32,
    pub strength: f32,
    pub amount: f32,
    pub adapts: bool,
}

/// An eye that gets used to dark and to bright places. See `openwarband_render::Adaptation`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Adaptation {
    pub dark: f32,
    pub bright: f32,
    pub seconds: f32,
}

/// Light around what is brighter than white.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bloom {
    pub strength: f32,
    pub spread: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shadows {
    pub distance: f32,
    pub cascades: u32,
    pub resolution: u32,
    pub split: f32,
    pub softness: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AmbientOcclusion {
    pub radius: f32,
    pub strength: f32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Person {
    /// Name in skins.txt. Empty for the first.
    pub skin: String,
    /// The numbers of the face. Without them it is the first of the skin, with neither hair nor beard.
    pub face: Option<[u64; 4]>,
    /// Item ids from item_kinds1.txt, worn or held.
    pub items: Vec<String>,
    /// This is a horse, and the only item says which one.
    pub horse: bool,
    /// Weapons hang from his belt and his back, and nothing is in his hands.
    pub puts_away: bool,
    /// Name in actions.txt. Empty for the rest pose.
    pub action: String,
    /// Which of the action's sequences to play.
    pub variant: usize,
    /// Share of the sequence that has passed, 0 to 1. Without it, `time` decides.
    pub progress: Option<f32>,
    /// Seconds that the person is ahead of `time`.
    pub ahead: f32,
    pub position: [f32; 3],
    /// Degrees, counter-clockwise from +Y.
    pub heading: f32,
    /// What is other about his items than in the table, in their order. Those behind the last one are as usual.
    pub changes: Vec<ItemChange>,
    /// Frames for some of his meshes, by the numbers that [`crate::stage::number_of`] gives them.
    pub frames: Vec<(u8, i32)>,
}

/// What scripts do to the look of an item when it is made.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ItemChange {
    /// Meshes that it has besides its own.
    pub more: Vec<ExtraMesh>,
    pub materials: Vec<OtherMaterial>,
    /// A colour for one of its meshes, as 0xAARRGGBB.
    pub colors: Vec<(usize, u32)>,
    /// The level of detail that it is always drawn at, from 1 on, or 0.
    pub level: u8,
}

/// `levels` are those of detail from the first one up to before the second one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtraMesh {
    pub mesh: String,
    pub material: Option<String>,
    pub levels: [usize; 2],
    pub color: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OtherMaterial {
    /// One of the meshes, or all.
    pub part: Option<usize>,
    pub material: String,
    pub levels: [usize; 2],
}

/// A mesh of the game standing on its own.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Prop {
    pub mesh: String,
    pub position: [f32; 3],
    /// Degrees, counter-clockwise from +Y.
    pub heading: f32,
}

impl Default for Army {
    fn default() -> Self {
        Self { soldiers: 100, position: None, spacing: 1.6 }
    }
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            module: "Native".into(),
            size: [960, 1280],
            camera: View::default(),
            lights: vec![LightSource::Directional {
                towards: [-0.45, 0.75, 0.8],
                color: [3.4, 3.2, 2.9],
                casts_shadow: true,
            }],
            sky: [0.42, 0.47, 0.55],
            ground: [0.16, 0.14, 0.12],
            sky_map: None,
            fog_color: [0.0; 3],
            fog_density: 0.0,
            encoded: false,
            gloss: 1.0,
            background: [0.32, 0.38, 0.46, 1.0],
            exposure: 1.0,
            tone_curve: ToneCurve::Neutral,
            white: None,
            contrast: 1.0,
            saturation: 1.0,
            adaptation: None,
            develop: None,
            effects: Effects::default(),
            detail: None,
            occlusion_culling: false,
            keep_order: false,
            time: 0.0,
            floor: 6.0,
            people: vec![],
            props: vec![],
            place: None,
            army: None,
        }
    }
}

impl Default for Place {
    fn default() -> Self {
        Self {
            scene: String::new(),
            hour: 12,
            clouds: 0,
            haze: 0,
            fog_distance: None,
            fog_color: None,
            sky: None,
            sun_light: None,
            ambient_light: None,
            ground_light: None,
            grass: 1.0,
            lamps: 1.0,
            air: Air::default(),
            change: SceneChange::default(),
        }
    }
}

impl Default for View {
    fn default() -> Self {
        Self { eye: [1.1, 3.6, 1.35], target: [0.0, 0.0, 0.95], fov: 34.0, near: 0.05, far: 500.0 }
    }
}

impl Default for SkyMap {
    fn default() -> Self {
        Self {
            mesh: String::new(),
            strength: [1.0; 3],
            light: None,
            high_range: false,
            turn: 0.0,
            visible: true,
        }
    }
}

impl Default for Effects {
    fn default() -> Self {
        let render::Effects { normal_maps, specular, temporal_antialiasing, .. } =
            Default::default();
        Self {
            normal_maps,
            specular,
            shadows: Some(Shadows::default()),
            // The original has none.
            ambient_occlusion: None,
            temporal_antialiasing,
            bloom: Some(Bloom::default()),
        }
    }
}

impl Default for Adaptation {
    fn default() -> Self {
        let render::Adaptation { dark, bright, seconds } = Default::default();
        Self { dark, bright, seconds }
    }
}

impl Default for Develop {
    fn default() -> Self {
        let render::Develop {
            curve,
            range,
            exposure,
            mean,
            most,
            threshold,
            power,
            strength,
            amount,
            adapts,
        } = Default::default();
        Self { curve, range, exposure, mean, most, threshold, power, strength, amount, adapts }
    }
}

impl Develop {
    /// A line of `postfx.txt`.
    pub fn of(effect: &PictureEffect) -> Self {
        let [range, exposure, mean, most] = effect.exposure;
        let [threshold, power, strength, amount] = effect.glow;
        let curve = effect.curve;
        Self {
            curve,
            range,
            exposure,
            mean,
            most,
            threshold,
            power,
            strength,
            amount,
            adapts: true,
        }
    }

    fn numbers(self) -> render::Develop {
        let Self { curve, range, exposure, mean, most, threshold, power, strength, amount, adapts } =
            self;
        render::Develop {
            curve,
            range,
            exposure,
            mean,
            most,
            threshold,
            power,
            strength,
            amount,
            adapts,
        }
    }
}

impl Default for Bloom {
    fn default() -> Self {
        let render::Bloom { strength, spread } = Default::default();
        Self { strength, spread }
    }
}

impl Default for Shadows {
    fn default() -> Self {
        let render::Shadows { distance, cascades, resolution, split, softness } =
            Default::default();
        Self { distance, cascades, resolution, split, softness }
    }
}

impl Default for AmbientOcclusion {
    fn default() -> Self {
        let render::AmbientOcclusion { radius, strength } = Default::default();
        Self { radius, strength }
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

impl View {
    /// The camera for a picture of this size.
    pub fn seen_at(&self, size: [u32; 2]) -> Camera {
        let [width, height] = size.map(|edge| edge as f32);
        let (eye, target) = (Vec3::from(self.eye), Vec3::from(self.target));
        let fov = self.fov.to_radians();
        Camera::look_at(eye, target, fov, width / height, self.near, self.far)
    }
}

impl Scene {
    pub fn camera(&self) -> Camera {
        self.camera.seen_at(self.size)
    }

    pub fn lights(&self) -> Vec<render::Light> {
        let mut is_first = true;
        let light = |light: &LightSource| match *light {
            LightSource::Directional { towards, color, casts_shadow } => render::Light {
                kind: LightKind::Directional,
                place: towards,
                color,
                range: 0.0,
                casts_shadow: std::mem::take(&mut is_first) && casts_shadow,
            },
            LightSource::Point { position, color, range } => render::Light {
                kind: LightKind::Point,
                place: position,
                color,
                range,
                casts_shadow: false,
            },
        };
        self.lights.iter().map(light).collect()
    }

    pub fn fog(&self) -> Fog {
        let low = self.place.as_ref().and_then(|place| place.air.low_fog);
        let low = low.map(|low| LowFog { base: low.base, depth: low.depth, more: low.more });
        Fog { color: self.fog_color, density: self.fog_density, low: low.unwrap_or_default() }
    }

    pub fn output(&self) -> Output {
        let tone_curve = match self.tone_curve {
            ToneCurve::None => render::ToneCurve::None,
            ToneCurve::Neutral => render::ToneCurve::Neutral,
            ToneCurve::Film => render::ToneCurve::Film,
        };
        let eye = |eye: Adaptation| render::Adaptation {
            dark: eye.dark,
            bright: eye.bright,
            seconds: eye.seconds,
        };
        Output {
            exposure: self.exposure,
            tone_curve,
            white: self.white.unwrap_or(f32::INFINITY),
            contrast: self.contrast,
            saturation: self.saturation,
            adaptation: self.adaptation.map(eye),
            develop: self.develop.map(Develop::numbers),
        }
    }

    pub fn order(&self) -> TransparentOrder {
        if self.keep_order { TransparentOrder::AsGiven } else { TransparentOrder::FarToNear }
    }

    pub fn effects(&self) -> render::Effects {
        let shadows = |s: Shadows| render::Shadows {
            distance: s.distance,
            cascades: s.cascades,
            resolution: s.resolution,
            split: s.split,
            softness: s.softness,
        };
        let occlusion = |o: AmbientOcclusion| render::AmbientOcclusion {
            radius: o.radius,
            strength: o.strength,
        };
        render::Effects {
            normal_maps: self.effects.normal_maps,
            specular: self.effects.specular,
            shadows: self.effects.shadows.map(shadows),
            ambient_occlusion: self.effects.ambient_occlusion.map(occlusion),
            temporal_antialiasing: self.effects.temporal_antialiasing,
            bloom: self
                .effects
                .bloom
                .map(|b| render::Bloom { strength: b.strength, spread: b.spread }),
        }
    }
}
