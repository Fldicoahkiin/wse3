//! The light of an hour, and the view from an entry point.

use crate::{
    place::{sky, towards_sun},
    scene::{Develop, LightSource, Place, Scene, SkyMap, ToneCurve, View},
};
use anyhow::{Context, Result};
use glam::Vec3;
use openwarband_assets::{Library, ObjectKind, Scene as Site, Sky};
use openwarband_terrain::Country;
use std::f32::consts::PI;

/// Degrees. The sun is painted a quarter of a turn from where the table has it, in every sky.
const SKY_TURN: f32 = -90.0;
/// Metres of sight below which fog lets no sun through.
const THICK: f32 = 180.0;
/// Share of the colour of the fog that ambient light gets when it is that thick.
const GLOW: f32 = 0.2;
/// A sun that is no stronger throws no shadows.
const FAINT: f32 = 0.1;
/// The colour of the ground where the table names none, by `module_ground_specs.py`.
pub(crate) const USUAL_GROUND: [f32; 3] = [0.61, 0.72, 0.15];
/// Share of the sun that comes back from the ground, by `get_startup_ground_ambient_light`.
const BACK: f32 = 0.33;
/// Ambient light in rooms, from above and from below.
const ROOM: [f32; 2] = [0.03, 0.02];
/// What is done to pictures of rooms.
const INDOORS: &str = "pfx_indoors";

/// A place in the light of its hour, with a camera that sees near and far enough for it. The camera
/// still has to be put somewhere: see [`stand`] and [`View::look`].
pub fn visit(library: &Library, place: Place, size: [u32; 2]) -> Result<Scene> {
    let mut scene = Scene {
        size,
        place: Some(place),
        camera: View { fov: 60.0, far: 3000.0, near: 0.1, ..Default::default() },
        ..Default::default()
    };
    light(&mut scene, library)?;
    Ok(scene)
}

/// Sets sun, sky, ambient light and fog to those of the scene's place and hour.
///
/// Light counts as in the shaders of the original: a white surface that faces a light of 1 shows 1.
pub fn light(scene: &mut Scene, library: &Library) -> Result<()> {
    let place = scene.place.as_ref().context("the scene is at no place")?;
    let site = &place.site(library)?;
    scene.tone_curve = ToneCurve::None;
    scene.encoded = true;
    if site.indoors() {
        let effect = library.picture_effect(INDOORS);
        let [ambient, _, gloss] = effect.map_or([1.0; 3], |effect| effect.light);
        scene.lights = vec![];
        [scene.sky, scene.ground] = ROOM.map(|light| [light * ambient; 3]);
        scene.gloss = gloss;
        scene.background = [0.0, 0.0, 0.0, 1.0];
        scene.develop = effect.map(Develop::of);
        return Ok(());
    }
    let day = Daylight::new(library, site);
    let sky = day.sky(place).context("the table has no sky for this hour")?;
    let effect = library.picture_effect(&sky.effect);
    let factors = effect.map_or([1.0; 3], |effect| effect.light);
    let air = Air::over(sky, place);
    let [sun, ambient, ground] = day.light(place);
    let mut lights = vec![LightSource::Directional {
        towards: towards_sun(sky).into(),
        color: sun.map(|color| color * factors[1] * PI),
        casts_shadow: sky.casts_shadow() && Vec3::from(sun).length() >= FAINT,
    }];
    if sky.hemisphere != [0.0; 3] {
        let color = sky.hemisphere.map(|color| color * PI);
        let towards = [0.0, 0.0, 1.0];
        lights.push(LightSource::Directional { towards, color, casts_shadow: false });
    }
    scene.lights = lights;
    scene.sky = ambient.map(|light| light * factors[0]);
    scene.ground = ground.map(|light| light * factors[0]);
    scene.gloss = factors[2];
    scene.fog_color = air.color.map(|number| number.powf(2.2));
    scene.fog_density = air.density();
    scene.sky_map = Some(SkyMap {
        mesh: sky.mesh.clone(),
        strength: [1.0; 3],
        // The numbers above are all the light that comes from the sky.
        light: Some([0.0; 3]),
        high_range: true,
        turn: SKY_TURN,
        ..Default::default()
    });
    scene.develop = effect.map(Develop::of);
    Ok(())
}

/// The light of the sky over a scene, for whatever hour and weather it has.
#[derive(Clone, Debug)]
pub struct Daylight {
    skies: Vec<Sky>,
    ground: [f32; 3],
}

impl Daylight {
    pub fn new(library: &Library, site: &Site) -> Self {
        let kind = site
            .code()
            .and_then(|code| library.grounds.get(usize::from(Country::of(code).usual()))?.color);
        Self { skies: library.skies.clone(), ground: kind.unwrap_or(USUAL_GROUND) }
    }

    fn sky(&self, place: &Place) -> Option<&Sky> {
        let chosen = place.sky.and_then(|row| self.skies.get(row));
        chosen.or_else(|| sky(&self.skies, place.hour, place.clouds))
    }

    /// Light of the sun, from the sky and from the ground, as `get_startup_sun_light` and its like answer.
    pub fn light(&self, place: &Place) -> [[f32; 3]; 3] {
        let own = self.sky(place).map_or([[0.0; 3]; 3], |sky| {
            Air::over(sky, place).light(sky.sun, sky.ambient, self.ground)
        });
        let chosen = [place.sun_light, place.ambient_light, place.ground_light];
        std::array::from_fn(|n| chosen[n].unwrap_or(own[n]))
    }
}

/// Haze and fog between the sky and the ground. The rules are those by which `get_startup_sun_light` and its
/// like answer in the original.
pub(crate) struct Air {
    /// From 0 for none to 1 for fog that lets no sun through.
    thickness: f32,
    /// As numbers of a picture.
    pub(crate) color: [f32; 3],
}

impl Air {
    fn over(sky: &Sky, place: &Place) -> Self {
        let fog = [16, 8, 0].map(|shift| (sky.fog_color >> shift & 0xff) as f32 / 255.0);
        Self::new(place.haze, place.fog_distance, place.fog_color.unwrap_or(fog))
    }

    pub(crate) fn new(haze: u32, distance: Option<f32>, color: [f32; 3]) -> Self {
        let thickness = match distance {
            Some(metres) => (THICK / metres.max(1.0)).min(1.0),
            None if haze >= 100 => 1.0,
            None => 0.006 + 0.13 * (haze as f32 / 100.0).powi(2),
        };
        Self { thickness, color }
    }

    /// Light of the sun, from the sky, and from the ground, for the colours that the tables have for them.
    pub(crate) fn light(
        &self,
        sun: [f32; 3],
        ambient: [f32; 3],
        ground: [f32; 3],
    ) -> [[f32; 3]; 3] {
        let sun = sun.map(|light| light * (1.0 - self.thickness).powf(1.5));
        let ambient = [0, 1, 2].map(|n| ambient[n] + self.color[n] * GLOW * self.thickness);
        [sun, ambient, [0, 1, 2].map(|n| ground[n] * (ambient[n] + BACK * sun[n]))]
    }

    /// Share of light that is lost on each metre, for `exp(-density * metres)`.
    ///
    /// The shaders of the original take a density too. How it comes from the distance is not published. Here
    /// half of the light is left at that distance.
    pub(crate) fn density(&self) -> f32 {
        std::f32::consts::LN_2 * self.thickness / THICK
    }
}

impl View {
    pub fn look(&mut self, eye: [f32; 3], toward: [f32; 3]) {
        self.eye = eye;
        self.target = (Vec3::from(eye) + Vec3::from(toward)).into();
    }
}

/// Puts the eye above an entry point, looking where people who enter there look.
pub fn stand(scene: &mut Scene, library: &Library, entry: u32, above: f32) -> Result<()> {
    let place = scene.place.as_ref().context("the scene is at no place")?;
    let file = library.scene_file(&place.scene)?;
    let is_entry =
        |o: &&openwarband_assets::Object| o.kind == ObjectKind::Entry && o.entry == entry;
    let object = file.objects.iter().find(is_entry);
    let object = object.with_context(|| format!("{} has no entry {entry}", place.scene))?;
    let [x, y, z] = object.position;
    scene.camera.look([x, y, z + above], object.axes[1]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sun, ambient light and light from the ground at noon in the first village, as the running original told
    /// them, by haze, distance of the fog, and whether the fog is red.
    #[test]
    fn haze_and_fog_change_the_light_as_in_the_original() {
        let told = [
            (0, None, false, [1.29506, 1.18714, 1.05959, 0.05462, 0.08002, 0.15089, 0.20244]),
            (50, None, false, [1.23204, 1.12937, 1.00803, 0.05819, 0.08415, 0.15530, 0.19520]),
            (75, None, false, [1.15476, 1.05853, 0.94480, 0.06265, 0.08931, 0.16082, 0.18636]),
            (100, None, false, [0.0, 0.0, 0.0, 0.16376, 0.20631, 0.28576, 0.06878]),
            (
                0,
                Some(1000.0),
                false,
                [0.97035, 0.88949, 0.79393, 0.07373, 0.10213, 0.17450, 0.16546],
            ),
            (
                0,
                Some(200.0),
                false,
                [0.04132, 0.03788, 0.03381, 0.15278, 0.19361, 0.27220, 0.06990],
            ),
            (0, Some(50.0), false, [0.0, 0.0, 0.0, 0.16376, 0.20631, 0.28576, 0.06878]),
            (0, Some(200.0), true, [0.04132, 0.03788, 0.03381, 0.23396, 0.07925, 0.15008, 0.10399]),
        ];
        let worst = told.map(|(haze, distance, red, told)| {
            let own = [140.0 / 255.0, 162.0 / 255.0, 173.0 / 255.0];
            let air = Air::new(haze, distance, if red { [1.0, 0.0, 0.0] } else { own });
            let sky = ([1.3068, 1.1979, 1.0692], [0.053961, 0.079255, 0.150078]);
            let [sun, ambient, ground] = air.light(sky.0, sky.1, [0.42, 0.59, 0.17]);
            let ours = [sun, ambient, ground].concat();
            ours.iter().zip(told).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
        });
        assert!(worst.iter().all(|off| *off < 0.0001), "{worst:?}");
    }
}
