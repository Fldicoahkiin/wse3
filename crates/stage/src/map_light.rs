//! The light on the map of a campaign, its sky and its fog.
//!
//! There are colours for the day and for the night, with nothing in between: from one hour on the light goes towards the
//! other ones, and is there after a few seconds. Clouds and haze change the day. The sky is the first one of
//! `skyboxes.txt` in any weather, and only as bright as the light. This and the numbers are the original's. In WSE2 the
//! sun goes round with the hour, unless `bMapSunMoves` is off.

use crate::scene::{Develop, LightSource, Scene, SkyMap, ToneCurve};
use anyhow::{Context, Result};
use glam::Vec3;
use openwarband_assets::Library;
use std::f32::consts::{LN_2, PI, TAU};

/// What is done to the finished picture of the map.
const EFFECT: &str = "pfx_map_params";
/// Towards the sun, where it does not move.
const SUN: Vec3 = Vec3::new(0.8, 0.6, 1.0);
/// Degrees above the ground at night, and by how much more at noon.
const LOWEST: f32 = 20.0;
const RISES: f32 = 30.0;
/// The share of the way to other colours that is left after a second, as a power of e.
const SETTLES: f32 = 0.9;

/// Hour and weather on the map, and from how far away it is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    /// From 0 up to below 24.
    pub hour: f32,
    /// From 0 to 1.
    pub clouds: f32,
    pub haze: f32,
    /// Hours at which the day begins and ends.
    pub day: [f32; 2],
    pub sun_moves: bool,
    /// Units from the eye to what it looks at.
    pub distance: f32,
}

impl Weather {
    /// Towards the light. If it moves, it goes once around the sky in a day, over the north at noon. By day it rises, and
    /// by night it stays as low as at dawn.
    fn towards_light(&self) -> Vec3 {
        if !self.sun_moves {
            return SUN.normalize();
        }
        let since_noon = self.hour - 12.0;
        let [begins, ends] = self.day;
        let high = (since_noon / (ends - begins).max(0.1) * PI).cos();
        let is_day = (begins..ends).contains(&self.hour);
        let rises = if is_day { high.max(0.0) } else { 0.0 };
        let (up, level) = (LOWEST + RISES * rises).to_radians().sin_cos();
        let (east, north) = (since_noon / 24.0 * TAU).sin_cos();
        Vec3::new(east * level, north * level, up)
    }

    /// Fog on each unit of the way, as a power of 2.
    fn fog(&self) -> f32 {
        let (clouds, haze) = (self.clouds, self.haze);
        let mut fog = 0.08 * (1.0 + clouds) * (0.4 + haze).powi(2) / (10.0 + self.distance);
        for (from, more) in [(0.9, 1.7), (0.94, 1.6), (0.98, 1.5)] {
            if haze > from {
                fog *= more;
            }
        }
        fog
    }
}

/// Colours of the light, which take a while to change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    pub sun: Vec3,
    pub around: Vec3,
    pub fog: Vec3,
}

impl Default for Glow {
    /// As a map begins, before it goes towards those of its hour.
    fn default() -> Self {
        Self {
            sun: Vec3::new(0.5, 0.48, 0.47),
            around: Vec3::new(0.35, 0.37, 0.4),
            fog: Vec3::splat(0.8),
        }
    }
}

impl Glow {
    fn of(weather: &Weather) -> Self {
        let (clouds, haze) = (weather.clouds, weather.haze);
        if !(weather.day[0]..weather.day[1]).contains(&weather.hour) {
            return Self {
                sun: Vec3::new(0.095, 0.116, 0.24),
                around: Vec3::new(0.035, 0.04, 0.14),
                fog: Vec3::new(0.11, 0.18, 0.25),
            };
        }
        Self {
            sun: Vec3::new(0.339, 0.3, 0.198) * (3.3 - 2.0 * clouds - haze),
            around: Vec3::new(0.24, 0.28, 0.44) + 0.08 * (1.0 + 2.0 * clouds + 2.0 * haze),
            fog: Vec3::new(0.65, 0.68, 0.71),
        }
    }

    /// Goes towards the colours of some weather for so many seconds.
    pub fn settle(&mut self, weather: &Weather, seconds: f32) {
        let to = Self::of(weather);
        let share = 1.0 - (-SETTLES * seconds.max(0.0)).exp();
        self.sun = self.sun.lerp(to.sun, share);
        self.around = self.around.lerp(to.around, share);
        self.fog = self.fog.lerp(to.fog, share);
    }
}

/// Sets the light of a scene to that of the map.
pub fn light(scene: &mut Scene, library: &Library, weather: &Weather, glow: &Glow) -> Result<()> {
    let sky = library.skies.first().context("the table of skies is empty")?;
    let effect = library.picture_effect(EFFECT);
    let [around, sun, gloss] = effect.map_or([1.0; 3], |effect| effect.light);
    scene.lights = vec![LightSource::Directional {
        towards: weather.towards_light().into(),
        color: (glow.sun * sun * PI).into(),
        casts_shadow: true,
    }];
    scene.sky = (glow.around * around).into();
    scene.ground = scene.sky;
    scene.gloss = gloss;
    // It reaches the shaders with a byte for each part.
    let fog = glow.fog.map(|part| ((part * 256.0).floor() / 255.0).clamp(0.0, 1.0));
    scene.fog_color = fog.map(|part| part.powf(2.2)).into();
    scene.fog_density = weather.fog() * LN_2;
    let [red, green, blue] = scene.fog_color;
    scene.background = [red, green, blue, 1.0];
    scene.sky_map = Some(SkyMap {
        mesh: sky.mesh.clone(),
        strength: (glow.sun + glow.around).min(Vec3::ONE).into(),
        // The light from around is all that comes from the sky.
        light: Some([0.0; 3]),
        high_range: true,
        ..SkyMap::default()
    });
    scene.tone_curve = ToneCurve::None;
    scene.encoded = true;
    scene.develop = effect.map(Develop::of);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: Weather = Weather {
        hour: 12.0,
        clouds: 0.5,
        haze: 0.5,
        day: [4.0, 20.0],
        sun_moves: true,
        distance: 5.0,
    };

    /// What the shaders of WSE2 1.1.5.9 were given one after the other, from noon on. Its hour is known from how far the
    /// light has gone round.
    #[test]
    fn the_light_goes_round_as_in_wse2() {
        for told in [
            [-0.0139, 0.6427, 0.7660],
            [0.2155, 0.6189, 0.7554],
            [0.3900, 0.5605, 0.7306],
            [0.6663, 0.3602, 0.6530],
            [0.8429, 0.0396, 0.5366],
            [0.8697, -0.2272, 0.4382],
            [0.7908, -0.5076, 0.3420],
        ] {
            let told = Vec3::from(told);
            let hour = 12.0 + told.x.atan2(told.y) / TAU * 24.0;
            let towards = Weather { hour, ..NOON }.towards_light();
            assert!(towards.abs_diff_eq(told, 3e-4), "{towards} and not {told} at {hour}");
        }
        let still = |hour| Weather { hour, sun_moves: false, ..NOON }.towards_light();
        assert_eq!(still(3.0), still(15.0));
        assert!((still(3.0).z.asin().to_degrees() - 45.0).abs() < 1e-3);
    }

    #[test]
    fn night_falls_at_once_and_takes_a_few_seconds() {
        let mut glow = Glow::default();
        glow.settle(&NOON, 100.0);
        assert!(glow.sun.abs_diff_eq(Vec3::new(0.61, 0.54, 0.356), 1e-3), "{glow:?}");
        assert!(glow.around.abs_diff_eq(Vec3::new(0.48, 0.52, 0.68), 1e-3), "{glow:?}");
        let [mut late, mut night] = [glow; 2];
        late.settle(&Weather { hour: 19.99, ..NOON }, 1.0);
        assert!(late.sun.abs_diff_eq(glow.sun, 1e-3));
        night.settle(&Weather { hour: 20.0, ..NOON }, 1.0);
        let left = (night.sun.x - 0.095) / (glow.sun.x - 0.095);
        assert!((left - 0.4066).abs() < 1e-3, "{left}");
    }

    #[test]
    fn fog_gets_thicker_with_haze_and_thinner_from_far_away() {
        assert!((NOON.fog() - 0.00648).abs() < 1e-5, "{}", NOON.fog());
        let far = Weather { distance: 35.0, ..NOON }.fog();
        assert!((far - NOON.fog() / 3.0).abs() < 1e-6);
        let thick = Weather { haze: 1.0, clouds: 0.0, ..NOON }.fog();
        assert!((thick - 0.08 * 1.96 / 15.0 * 1.7 * 1.6 * 1.5).abs() < 1e-5);
    }
}
