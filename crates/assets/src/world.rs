//! The tables behind a scene: scenes, props, plants, kinds of ground and skies.
//!
//! Columns and flags are those that the public module system describes in `module_scenes.py`,
//! `header_scene_props.py`, `module_flora_kinds.py`, `module_ground_specs.py` and
//! `module_skyboxes.py`.

use crate::{
    Error, Result, format,
    script::{self, Started, Trigger},
    tables::Words,
};
use openwarband_terrain::{Code, Grid};
use serde::{Deserialize, Serialize};

/// A scene as the module declares it. What stands in it is in its own file.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub name: String,
    pub flags: u32,
    /// The room itself, for scenes that are one.
    pub mesh: Option<String>,
    /// Collision body of the room.
    pub body: Option<String>,
    /// X and Y between which the player can go, lowest first. Generated grounds have limits of their
    /// own instead.
    pub limits: [[f32; 2]; 2],
    /// What the ground is generated from, without the 0x.
    pub terrain: String,
    /// Height of the water in the table. -100 stands for the usual one, see [`Scene::water_level`].
    pub water: f32,
    /// The hills around a scene under the open sky.
    pub surroundings: Option<String>,
}

/// What somebody has changed about a scene behind the back of its line.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SceneChange {
    pub flags: Option<u32>,
    pub limits: Option<[[f32; 2]; 2]>,
    pub water: Option<f32>,
    pub terrain: Option<String>,
    /// The empty text stands for none.
    pub surroundings: Option<String>,
}

/// Climate of the region that a scene lies in, by the numbers of `header_terrain_types.py`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Climate {
    Steppe,
    Plain,
    Snow,
    Desert,
}

impl Scene {
    pub fn changed(&self, change: &SceneChange) -> Self {
        let SceneChange { flags, limits, water, terrain, surroundings } = change.clone();
        let around = |name: String| Some(name).filter(|name| !name.is_empty());
        Self {
            name: self.name.clone(),
            mesh: self.mesh.clone(),
            body: self.body.clone(),
            flags: flags.unwrap_or(self.flags),
            limits: limits.unwrap_or(self.limits),
            water: water.unwrap_or(self.water),
            terrain: terrain.unwrap_or_else(|| self.terrain.clone()),
            surroundings: surroundings.map_or_else(|| self.surroundings.clone(), around),
        }
    }

    pub fn indoors(&self) -> bool {
        self.flags & 1 != 0
    }

    /// Height of the water. Generated ground has it at -0.3 m where the table names none, as `get_water_level`
    /// tells in the running game. Rooms have none.
    pub fn water_level(&self) -> Option<f32> {
        match self.water {
            level if level > -100.0 => Some(level),
            _ => self.generated().then_some(-0.3),
        }
    }

    /// `sf_muddy_water`: its rivers are brown.
    pub fn muddy(&self) -> bool {
        self.flags & 0x1000 != 0
    }

    /// The ground comes from the terrain generator.
    pub fn generated(&self) -> bool {
        self.flags & 0x100 != 0
    }

    /// Climate, and whether the region is a forest.
    pub fn region(&self) -> Option<(Climate, bool)> {
        let region = self.terrain.parse::<Code>().ok()?.region();
        let climate = match region {
            2 | 10 => Climate::Steppe,
            1 | 3 | 9 | 11 => Climate::Plain,
            4 | 12 => Climate::Snow,
            5 | 13 => Climate::Desert,
            _ => return None,
        };
        Some((climate, region > 8))
    }

    /// What the ground is made from, for scenes that have a generated one.
    pub fn code(&self) -> Option<Code> {
        self.terrain.parse().ok().filter(|_| self.generated())
    }

    /// How the ground is divided. Scenes that a module keeps for later have no size.
    pub fn grid(&self) -> Option<Grid> {
        let code = self.code().filter(|code| code.width() > 0 && code.length() > 0);
        code.map(|code| code.grid())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropKind {
    pub name: String,
    pub flags: u64,
    pub mesh: Option<String>,
    /// Collision body. Nothing is stopped by a prop without one.
    pub body: Option<String>,
    pub(crate) triggers: Vec<Trigger>,
}

impl PropKind {
    /// Lights and particles that the prop's script adds when a scene starts at this hour.
    pub fn start(&self, scale: [f32; 3], hour: u32) -> Started {
        script::start(&self.triggers, scale, hour)
    }

    /// Stops only soldiers who are led by the game, by the last byte of its flags. In the table of
    /// Native these are the four props that are called `spr_ai_limiter`.
    pub fn only_for_soldiers(&self) -> bool {
        self.flags & 0xff == 8
    }

    /// Barriers, light sources and other things that only the scene editor shows.
    pub fn invisible(&self) -> bool {
        self.flags & 0x4000 != 0
    }

    /// It has a place among the shadows of the scene, which are there from the beginning and do not move. What scripts or
    /// physics may move has none unless it asks for one, and neither have those that only keep somebody in or out:
    /// `sokf_type_ai_limiter`, `sokf_type_ai_limiter3d` and `sokf_type_player_limiter`.
    pub fn casts_shadow(&self) -> bool {
        const MOVES: u64 = 0x2000 | 0x1_0000 | 0x4_0000;
        const ENFORCED: u64 = 0x10_0000;
        let stays = self.flags & MOVES == 0 || self.flags & ENFORCED != 0;
        stays && !matches!(self.flags & 0xff, 0x08 | 0x0d | 0x0e)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlantKind {
    pub name: String,
    flags: u64,
    /// One for each variation.
    pub meshes: Vec<String>,
    /// Collision bodies of the variations. Smaller plants have none.
    pub bodies: Vec<Option<String>>,
}

impl PlantKind {
    /// Stands at a right angle to the ground instead of upright.
    pub fn follows_ground(&self) -> bool {
        self.flags & 0x4_0000 != 0
    }

    /// Grows by itself where the player is, and is in no scene file.
    pub fn is_grass(&self) -> bool {
        self.flags & 0x8_0000 != 0
    }

    pub fn needs_green_ground(&self) -> bool {
        self.flags & 0x10_0000 != 0
    }

    /// Always there where it can grow.
    pub fn is_guaranteed(&self) -> bool {
        self.flags & 0x100_0000 != 0
    }

    pub fn is_tree(&self) -> bool {
        self.flags & 0x40_0000 != 0
    }

    /// The variant of a country that it grows in and no other one, or 0. See [`Code::variant`].
    pub fn variant(&self) -> u32 {
        (self.flags >> 48 & 0x7f) as u32
    }

    /// A share without a unit. Kinds of the game range from 0 to 1,500.
    pub fn density(&self) -> u32 {
        (self.flags >> 32 & 0xffff) as u32
    }

    pub fn grows_in(&self, climate: Climate, forest: bool) -> bool {
        let open = match climate {
            Climate::Plain => 0x4,
            Climate::Steppe => 0x8,
            Climate::Snow => 0x10,
            Climate::Desert => 0x20,
        };
        self.flags & if forest { open << 8 } else { open } != 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GroundKind {
    pub name: String,
    pub material: String,
    /// Material with the bare ground, which shows where this kind is thin.
    pub under: Option<String>,
    /// How often the texture repeats on 40 metres.
    pub size: f32,
    pub color: Option<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sky {
    pub mesh: String,
    flags: u32,
    /// What is done to the finished picture, by its name in `postfx.txt`.
    pub effect: String,
    /// Degrees
    pub sun_heading: f32,
    pub sun_altitude: f32,
    pub sun: [f32; 3],
    pub hemisphere: [f32; 3],
    pub ambient: [f32; 3],
    pub fog_start: f32,
    /// 0xAARRGGBB
    pub fog_color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayTime {
    Day,
    Dawn,
    Night,
}

impl Sky {
    pub fn time(&self) -> DayTime {
        match self.flags & 3 {
            0 => DayTime::Day,
            1 => DayTime::Dawn,
            _ => DayTime::Night,
        }
    }

    /// From 0 for a clear sky to 3.
    pub fn clouds(&self) -> u32 {
        self.flags >> 4 & 3
    }

    /// Meant for pictures with a high dynamic range.
    pub fn hdr(&self) -> bool {
        self.flags & 0x2000_0000 != 0
    }

    /// Its sun throws shadows. `sf_no_shadows` says that it does not.
    pub fn casts_shadow(&self) -> bool {
        self.flags & 0x1000_0000 == 0
    }
}

/// What is done to a finished picture, and how bright light is before. `module_postfx.py` names the numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureEffect {
    pub name: String,
    pub flags: u32,
    /// Which of four curves brings the light into the range of a screen.
    pub curve: u32,
    /// The range of the picture, a factor of the exposure, and those of the mean and of the most light.
    pub exposure: [f32; 4],
    /// From where on light spreads, to which power, how much of it, and how much of the blurred picture.
    pub glow: [f32; 4],
    /// Factors of ambient light, of the sun and of highlights.
    pub light: [f32; 3],
}

pub(crate) fn picture_effects(text: &str) -> Result<Vec<PictureEffect>> {
    let mut words = Words::new(text);
    let count = heading(&mut words, "postfx_paramsfile")?;
    let effect = |words: &mut Words| {
        let name = words.text()?.to_owned();
        let (flags, curve) = (words.number()?, words.number()?);
        let mut four =
            || Ok::<_, Error>([words.number()?, words.number()?, words.number()?, words.number()?]);
        let (exposure, glow, [ambient, sun, highlights, _]) = (four()?, four()?, four()?);
        let light = [ambient, sun, highlights];
        Ok(PictureEffect { name, flags, curve, exposure, glow, light })
    };
    (0..count).map(|_| effect(&mut words)).collect()
}

/// The game writes `none` or `0` where there is nothing.
fn some(word: &str) -> Option<String> {
    (!matches!(word, "none" | "0")).then(|| word.to_owned())
}

fn heading(words: &mut Words, kind: &str) -> Result<usize> {
    if [words.text()?, words.text()?, words.text()?] != [kind, "version", "1"] {
        return format(format!("not a version 1 {kind}"));
    }
    words.number()
}

pub(crate) fn scenes(text: &str) -> Result<Vec<Scene>> {
    let mut words = Words::new(text);
    let count = heading(&mut words, "scenesfile")?;
    let scene = |words: &mut Words| {
        let name = words.file_name()?.to_owned();
        words.skip(1)?;
        let flags = words.number()?;
        let mesh = some(words.text()?);
        let body = some(words.text()?);
        let limits = [[words.number()?, words.number()?], [words.number()?, words.number()?]];
        let water = words.number()?;
        let terrain = words.text()?.trim_start_matches("0x").to_owned();
        // Scenes that can be reached, and chests.
        words.names()?;
        words.names()?;
        let surroundings = some(words.text()?);
        Ok(Scene { name, flags, mesh, body, limits, terrain, water, surroundings })
    };
    (0..count).map(|_| scene(&mut words)).collect()
}

pub(crate) fn props(text: &str) -> Result<Vec<PropKind>> {
    let mut words = Words::new(text);
    let count = heading(&mut words, "scene_propsfile")?;
    let prop = |words: &mut Words| {
        let name = words.text()?.to_owned();
        let flags = words.number()?;
        words.skip(1)?;
        let mesh = some(words.text()?);
        let body = some(words.text()?);
        let triggers = (0..words.number::<usize>()?).map(|_| Trigger::parse(words));
        Ok(PropKind { name, flags, mesh, body, triggers: triggers.collect::<Result<_>>()? })
    };
    (0..count).map(|_| prop(&mut words)).collect()
}

pub(crate) fn plants(text: &str) -> Result<Vec<PlantKind>> {
    let mut words = Words::new(text);
    let count: usize = words.number()?;
    let plant = |words: &mut Words| {
        let name = words.text()?.to_owned();
        let flags: u64 = words.number()?;
        let tree = flags & 0x40_0000 != 0;
        let (mut meshes, mut bodies) = (vec![], vec![]);
        for _ in 0..words.number::<usize>()? {
            meshes.push(words.text()?.to_owned());
            bodies.push(some(words.text()?));
            if tree {
                // What they once looked like from afar.
                words.skip(2)?;
            }
        }
        if flags & 0x400_0000 != 0 {
            // How plants of one kind stand together.
            words.skip(2)?;
        }
        Ok(PlantKind { name, flags, meshes, bodies })
    };
    (0..count).map(|_| plant(&mut words)).collect()
}

pub(crate) fn grounds(text: &str) -> Result<Vec<GroundKind>> {
    let kind = |line: &str| {
        let mut words = Words::new(line);
        let name = words.text()?.to_owned();
        let flags: u32 = words.number()?;
        let material = words.text()?.to_owned();
        let size: f32 = words.number()?;
        let under = some(words.text()?);
        let mut color = || Ok::<_, Error>([words.number()?, words.number()?, words.number()?]);
        let color = if flags & 4 != 0 { Some(color()?) } else { None };
        if !(size.is_finite() && size > 0.0) {
            return format(format!("{name} has a texture of {size} metres"));
        }
        Ok(GroundKind { name, material, under, size, color })
    };
    text.lines().filter(|line| !line.trim().is_empty()).map(kind).collect()
}

pub(crate) fn skies(text: &str) -> Result<Vec<Sky>> {
    let mut words = Words::new(text);
    let count: usize = words.number()?;
    let color =
        |words: &mut Words| Ok::<_, Error>([words.number()?, words.number()?, words.number()?]);
    let sky = |words: &mut Words| {
        let mesh = words.text()?.to_owned();
        let flags = words.number()?;
        let [sun_heading, sun_altitude] = [words.number()?, words.number()?];
        // Strength of the flare
        words.skip(1)?;
        let effect = words.text()?.to_owned();
        Ok(Sky {
            mesh,
            flags,
            effect,
            sun_heading,
            sun_altitude,
            sun: color(words)?,
            hemisphere: color(words)?,
            ambient: color(words)?,
            fog_start: words.number()?,
            fog_color: words.number()?,
        })
    };
    (0..count).map(|_| sky(&mut words)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table with two scenes, each on two lines, of which the second has this name.
    fn second_scene(name: &str) -> Result<String> {
        let rest = "x 256 none none 0 0 100 100 -100 0x0\n  0 0 none";
        let table = format!("scenesfile version 1\n 2\nscn_first {rest}\n{name} {rest}\n");
        Ok(scenes(&table)?.remove(1).name)
    }

    /// The flags of `header_scene_props.py`.
    #[test]
    fn what_may_move_is_not_among_the_shadows_of_the_scene() {
        let casts = |flags: u64| {
            let (name, mesh, body) = (String::new(), None, None);
            PropKind { name, flags, mesh, body, triggers: vec![] }.casts_shadow()
        };
        let (moveable, dynamic, physics, enforced) = (0x1_0000, 0x2000, 0x4_0000, 0x10_0000);
        assert_eq!([0, moveable, dynamic, physics].map(casts), [true, false, false, false]);
        assert!(casts(moveable | enforced) && casts(dynamic | enforced));
        // A ladder, a barrier, and the three limiters.
        assert_eq!([0x0b, 0x09, 0x08, 0x0d, 0x0e].map(casts), [true, true, false, false, false]);
        assert!(!casts(0x08 | enforced));
    }

    #[test]
    fn scenes_keep_their_names() {
        assert_eq!(second_scene("scn_town_1-2.b").unwrap(), "scn_town_1-2.b");
    }

    #[test]
    fn a_scene_whose_name_leads_to_another_folder_is_an_error_with_its_line() {
        let names = ["..\\..\\x", "../x", "/x", "C:x", "a\0b", ".", ".."];
        let told = names.map(|name| {
            let error = second_scene(name).unwrap_err().to_string();
            error.starts_with("line 5: ") && error.ends_with("cannot be the name of a file")
        });
        assert_eq!(told, [true; 7]);
    }

    #[test]
    fn the_region_is_a_digit_of_the_terrain_code() {
        let scene = |code: &str| Scene {
            name: String::new(),
            flags: 0x100,
            mesh: None,
            body: None,
            limits: [[0.0; 2]; 2],
            terrain: code.into(),
            water: -100.0,
            surroundings: None,
        };
        let region = |code| scene(code).region();
        // Town 1 of the game lies in the steppe and village 1 in the plains.
        assert_eq!(
            region("a0001d9300031ccb0000156f000048ba0000361c"),
            Some((Climate::Steppe, true))
        );
        assert_eq!(
            region("0000000030081763000589620000338e00004f2c00005cfb"),
            Some((Climate::Plain, false))
        );
        assert_eq!(region("0"), None);
        // The outside of castle 10 is 298 by 295 metres in squares of 4.
        assert_eq!(
            scene("000000023007b23200049d2a00003c37000040ef000037cd").grid(),
            Some(Grid { cell: 4.0, columns: 75, rows: 74 })
        );
        assert_eq!(scene("0").grid(), None);
    }
}
