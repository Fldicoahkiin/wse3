//! Who has a shadow of his own, how dark it is, and when its picture is drawn anew.
//!
//! Near the camera it is a picture of him as the sun sees him, farther away a sheet with the outline of a standing man,
//! and beyond a distance nobody has one. That distance goes up and down with how many shadows there are.

use crate::ground::chance;
use glam::Vec3;
use openwarband_render::{Camera, MOST_SHADES, Shade};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
};

/// Half of the width and the height of a picture that changes nothing, in pixels.
const USUAL_SIZE: f32 = 1150.0;
/// Square metres from the camera from which on shadows get worse.
const GOOD_UNTIL: f32 = 12.25;
/// Units on the field above which those around the camera are counted, and how far away from it on the ground they are at most.
const MANY: usize = 60;
const AROUND: f32 = 15.0;
/// How good a shadow is above which there is only the picture, and below which there is only the sheet.
const PICTURE: f32 = 0.25;
const SHEET: f32 = 0.0225;
/// Below the first of these the sheet gets weaker, and it is gone at the second.
const WEAKER: [f32; 2] = [0.0009, 0.000_225];
/// A shadow that is no darker is not drawn.
const FAINT: f32 = 0.05;
/// The square of the distance from the camera within which people have shadows at least and at most, in square metres.
const WITHIN: [f32; 2] = [64.0, 40_000.0];
/// Pictures in a second of the best shadow.
const RATE: f32 = 25.0;
/// Seconds that a picture may stay longer, by chance.
const LATER: f32 = 0.01;
/// Texels along the edge of a picture.
pub(crate) const EDGE: u32 = 256;
/// The points that are mixed with each point of a shadow, as shares of its width and height. `blurred_read_alpha` of
/// `mbsrc.fx` has these steps of 6 texels.
pub(crate) const TAPS: [[f32; 2]; 4] = {
    const STEP: f32 = 6.0 / 256.0;
    [[-STEP, STEP], [STEP, STEP], [0.0, 2.0 * STEP], [0.0, 3.0 * STEP]]
};
/// The material of the sheet.
pub(crate) const SHEET_MATERIAL: &str = "shadow_default";
/// Where the man on `shadow_default.dds` is at least half there: from the left to the right and from the top to the bottom, as
/// shares of its width and height.
pub(crate) const MAN: [[f32; 2]; 2] = [[0.351_562_5, 0.664_062_5], [0.152_343_75, 0.945_312_5]];

/// What the player has chosen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rule {
    /// `character_shadow_detail` of the original, from 0 to 1.
    pub detail: f32,
    /// Pictures in a second at least, however far away somebody is.
    pub rate: f32,
}

impl Rule {
    /// So many people have a shadow, about.
    fn wanted(&self) -> usize {
        match self.detail {
            detail if detail > 0.75 => 64,
            detail if detail > 0.5 => 48,
            _ => 24,
        }
    }

    /// Seconds until the next picture of a shadow that is so good. `chance` goes from 0 to 1.
    fn lasts(&self, good: f32, chance: f32) -> f32 {
        1.0 / (RATE * good).max(self.rate).max(1e-3) + LATER * chance
    }
}

/// The share of a shadow's quality that is left with units at these places.
pub(crate) fn crowd(eye: Vec3, units: impl Iterator<Item = Vec3>) -> f32 {
    let count = |(all, around): (usize, usize), place: Vec3| {
        let is_near = (place - eye).truncate().length_squared() < AROUND * AROUND;
        (all + 1, around + usize::from(is_near))
    };
    let (all, around) = units.fold((0, 0), count);
    if all > MANY { crowded(around) } else { 1.0 }
}

/// The share of a shadow's quality that is left with so many units around the camera.
fn crowded(around: usize) -> f32 {
    match around {
        0..=8 => 1.0,
        9..=24 => 1.0 - 0.025 * (around - 8) as f32,
        _ => 0.6,
    }
}

/// How good the shadow of somebody is, by the square of his distance from the camera. `crowd` comes from [`crowded`].
fn good(size: [u32; 2], detail: f32, crowd: f32, square: f32) -> f32 {
    let [width, height] = size.map(|edge| edge as f32);
    (width + height) / 2.0 / USUAL_SIZE * detail * crowd * (GOOD_UNTIL / square).min(1.0)
}

/// How strong the picture and the sheet of such a shadow are.
fn strengths(good: f32) -> [f32; 2] {
    let between = |low: f32, high: f32| (good - low) / (high - low);
    match good {
        _ if good > PICTURE => [1.0, 0.0],
        _ if good >= SHEET => {
            let picture = between(SHEET, PICTURE);
            [picture, 1.0 - picture]
        }
        _ if good >= WEAKER[0] => [0.0, 1.0],
        _ if good >= WEAKER[1] => [0.0, between(WEAKER[1], WEAKER[0])],
        _ => [0.0, 0.0],
    }
}

/// How far from the camera people have shadows, as the square of the distance.
#[derive(Clone, Copy, Debug)]
struct Within(f32);

impl Within {
    /// Gets closer to a distance at which as many people have a shadow as are wanted. So many had one in the last picture.
    fn settle(&mut self, drawn: usize, wanted: usize) {
        let factor = match drawn {
            _ if 2 * drawn >= 3 * wanted => 0.5,
            _ if drawn >= wanted => 0.95,
            _ if 2 * drawn < wanted => 1.05,
            _ => 1.0,
        };
        self.0 = (self.0 * factor).clamp(WITHIN[0], WITHIN[1]);
    }
}

/// Somebody who could have a shadow.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Caster {
    /// Nobody else has it, for as long as he is there.
    pub name: u64,
    /// Where he is, and where he was in the moment before.
    pub place: Vec3,
    pub before: Vec3,
    /// The player, or the horse that he rides. His shadow is as good as can be.
    pub is_player: bool,
    /// Who it is, for whoever asks.
    pub who: usize,
}

/// A shadow as it is drawn until the next picture of it.
#[derive(Clone, Copy, Debug)]
struct Holder {
    slot: u32,
    picture: u64,
    /// When the next picture is drawn.
    until: f32,
    /// The round in which he had it last.
    round: u64,
}

/// A caster who has a shadow in this moment.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Chosen {
    pub caster: Caster,
    strength: [f32; 2],
    good: f32,
}

/// Names of pictures. No two have the same one, in whatever scene they are.
static PICTURES: AtomicU64 = AtomicU64::new(1);

/// The shadows of people from moment to moment.
#[derive(Debug, Default)]
pub(crate) struct Keeper {
    /// Nothing before the first picture.
    within: Option<Within>,
    drawn: usize,
    holders: HashMap<u64, Holder>,
    round: u64,
    time: f32,
    /// How many pictures there have been. Chance goes by it, so that the same course always has the same pictures.
    count: i32,
}

/// Whether a picture shows something of the shadow of somebody who is so large. `towards` points at the sun.
fn is_in_view(camera: &Camera, place: Vec3, large: f32, towards: Vec3) -> bool {
    // From him down to the ground behind him.
    let long = 2.0 * large / towards.z.max(0.1);
    let (middle, reach) = (place - towards * long / 2.0, large + long / 2.0);
    let way = middle + Vec3::Z * large - Vec3::from(camera.position);
    let [right, up, ahead] = [camera.right, camera.up, camera.forward].map(Vec3::from);
    let beyond = |aside: Vec3, edge: f32| {
        // How far it lies outside of a side of the view.
        let normal = aside * camera.near - ahead * edge;
        way.dot(normal) > reach * normal.length()
    };
    way.dot(ahead) > -reach
        && !beyond(right, camera.right_edge)
        && !beyond(-right, -camera.left_edge)
        && !beyond(up, camera.top_edge)
        && !beyond(-up, -camera.bottom_edge)
}

impl Keeper {
    /// Decides who has a shadow in a picture, the nearest first. `crowd` is what [`crowd`] has found.
    pub fn choose(
        &mut self,
        (camera, size): (&Camera, [u32; 2]),
        rule: &Rule,
        (towards, crowd): (Vec3, f32),
        casters: impl Iterator<Item = Caster>,
    ) -> Vec<Chosen> {
        /// Metres from the middle of a horse with its rider to the end of his lance.
        const LARGE: f32 = 2.5;
        let eye = Vec3::from(camera.position);
        let wanted = rule.wanted();
        let within = self.within.map_or(WITHIN[1], |mut within| {
            within.settle(self.drawn, wanted);
            within.0
        });
        let choose = |caster: Caster| {
            let square = caster.place.distance_squared(eye);
            if square > within {
                return None;
            }
            let good = if caster.is_player { 1.0 } else { good(size, rule.detail, crowd, square) };
            let strength = strengths(good).map(|own| if own > FAINT { own } else { 0.0 });
            let is_there = strength != [0.0; 2] && is_in_view(camera, caster.place, LARGE, towards);
            is_there.then_some((square, Chosen { caster, strength, good }))
        };
        let mut chosen: Vec<_> = casters.filter_map(choose).collect();
        let mut within = within;
        if self.within.is_none() && chosen.len() >= wanted {
            // In the first picture it is where it would get to after some more.
            let near = chosen.select_nth_unstable_by(wanted - 1, |a, b| a.0.total_cmp(&b.0)).1.0;
            within = near.max(WITHIN[0]);
            chosen.retain(|(square, _)| *square <= within);
        }
        let count = chosen.len();
        if count > MOST_SHADES {
            chosen.select_nth_unstable_by(MOST_SHADES, |a, b| a.0.total_cmp(&b.0));
            chosen.truncate(MOST_SHADES);
        }
        (self.within, self.drawn) = (Some(Within(within)), count);
        chosen.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.caster.name.cmp(&b.1.caster.name)));
        chosen.into_iter().map(|(_, own)| own).collect()
    }

    /// The shades of those who were chosen. For each of them `draws` has the place of what he is made of among the draws.
    pub fn shades(
        &mut self,
        chosen: &[Chosen],
        rule: &Rule,
        time: f32,
        draws: &[[u32; 3]],
    ) -> Vec<Shade> {
        if time < self.time {
            self.holders.clear();
        }
        self.time = time;
        self.round += 1;
        for own in chosen {
            if let Some(holder) = self.holders.get_mut(&own.caster.name) {
                holder.round = self.round;
            }
        }
        // Whoever has none any more leaves his picture to somebody else.
        self.holders.retain(|_, holder| holder.round == self.round);
        let mut free = [true; MOST_SHADES];
        self.holders.values().for_each(|holder| free[holder.slot as usize] = false);
        let mut free = (0..).zip(free).filter(|(_, free)| *free).map(|(slot, _)| slot);
        let shade = |(own, draws): (&Chosen, &[u32; 3])| {
            let Caster { name, place, .. } = own.caster;
            let old = self.holders.get(&name).copied();
            let holder = match old {
                Some(old) if time < old.until => old,
                _ => {
                    let slot = old.map(|old| old.slot).or_else(|| free.next())?;
                    let picture = PICTURES.fetch_add(1, Ordering::Relaxed);
                    self.count = self.count.wrapping_add(1);
                    let chance = |seed: u32| chance(slot as i32, self.count, seed);
                    let lasts = rule.lasts(own.good, chance(0));
                    // The first one does not stay as long, so that those who come together get their next ones one by one.
                    let until = time + if old.is_some() { lasts } else { lasts * chance(1) };
                    let holder = Holder { slot, picture, until, round: self.round };
                    self.holders.insert(name, holder);
                    holder
                }
            };
            Some(Shade {
                slot: holder.slot,
                name: holder.picture,
                place,
                taken: place,
                strength: own.strength,
                draws: *draws,
            })
        };
        chosen.iter().zip(draws).filter_map(shade).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: [u32; 2] = [1920, 1080];
    const USUAL: Rule = Rule { detail: 0.5, rate: 8.0 };

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    /// The values are worked out by hand from `(1920 + 1080) / 2 / 1150 = 1.304348`.
    #[test]
    fn a_shadow_gets_worse_with_the_square_of_the_distance() {
        let at = |metres: f32, crowd: f32| good(WIDE, 0.5, crowd, metres * metres);
        assert!(near(at(1.0, 1.0), 0.652_174) && near(at(3.5, 1.0), 0.652_174));
        assert!(near(at(7.0, 1.0), 0.163_043) && near(at(7.0, 0.6), 0.097_826));
        assert!(near(good([1280, 720], 1.0, 1.0, 1.0), 0.869_565));
    }

    #[test]
    fn each_part_of_the_way_has_its_mixture_of_picture_and_sheet() {
        let same = |good: f32, [picture, sheet]: [f32; 2]| {
            let got = strengths(good);
            assert!(near(got[0], picture) && near(got[1], sheet), "{good}: {got:?}");
        };
        same(0.3, [1.0, 0.0]);
        same(0.25, [1.0, 0.0]);
        // (0.13625 - 0.0225) / 0.2275
        same(0.136_25, [0.5, 0.5]);
        same(0.0225, [0.0, 1.0]);
        same(0.01, [0.0, 1.0]);
        same(0.0009, [0.0, 1.0]);
        // (0.0005625 - 0.000225) / 0.000675
        same(0.000_562_5, [0.0, 0.5]);
        same(0.000_225, [0.0, 0.0]);
        same(0.0002, [0.0, 0.0]);
    }

    #[test]
    fn shadows_are_worse_in_a_crowd_around_the_camera() {
        let all = [0, 8, 9, 24, 25, 500].map(crowded);
        for (got, wanted) in all.into_iter().zip([1.0, 1.0, 0.975, 0.6, 0.6, 0.6]) {
            assert!(near(got, wanted), "{all:?}");
        }
        // Nine of them stand within 15 metres on the ground, however high the camera is. Up to 60 units are no crowd.
        let of = |count: usize| {
            let places = (0..count).map(|n| Vec3::X * if n < 9 { 14.9 } else { 15.1 });
            crowd(Vec3::Z * 50.0, places)
        };
        assert!(near(of(60), 1.0) && near(of(61), 0.975));
    }

    #[test]
    fn the_distance_follows_how_many_shadows_there_are() {
        let after = |square: f32, drawn: usize| {
            let mut within = Within(square);
            within.settle(drawn, 24);
            within.0
        };
        assert_eq!([after(1000.0, 36), after(1000.0, 35)], [500.0, 950.0]);
        assert_eq!([after(1000.0, 24), after(1000.0, 23)], [950.0, 1000.0]);
        assert_eq!([after(1000.0, 12), after(1000.0, 11)], [1000.0, 1050.0]);
        assert_eq!([after(70.0, 500), after(39_000.0, 0)], [64.0, 40_000.0]);
        let wanted = |detail: f32| Rule { detail, ..USUAL }.wanted();
        assert_eq!([0.0, 0.5, 0.51, 0.75, 0.76].map(wanted), [24, 24, 48, 48, 64]);
    }

    #[test]
    fn good_shadows_are_drawn_more_often() {
        assert!(near(USUAL.lasts(1.0, 0.0), 0.04) && near(USUAL.lasts(1.0, 1.0), 0.05));
        assert!(near(USUAL.lasts(0.5, 0.0), 0.08));
        // Nobody has fewer than eight in a second.
        assert!(near(USUAL.lasts(0.01, 0.0), 0.125));
        assert!(near(Rule { rate: 0.0, ..USUAL }.lasts(0.01, 0.0), 4.0));
    }

    const SUN: Vec3 = Vec3::new(0.0, -0.6, 0.8);

    fn camera() -> Camera {
        let eye = Vec3::new(0.0, 0.0, 2.0);
        Camera::look_at(eye, eye + Vec3::Y, 75f32.to_radians(), 16.0 / 9.0, 0.1, 1250.0)
    }

    fn people(count: usize, apart: f32) -> Vec<Caster> {
        let person = |n: usize| {
            let place = Vec3::new(0.0, 4.0 + n as f32 * apart, 0.0);
            Caster { name: n as u64, place, before: place, is_player: false, who: n }
        };
        (0..count).map(person).collect()
    }

    #[test]
    fn as_many_people_have_a_shadow_as_the_player_has_chosen() {
        let (camera, people) = (camera(), people(2000, 0.5));
        let mut keeper = Keeper::default();
        let mut counts = vec![];
        for _ in 0..200 {
            let view = (&camera, WIDE);
            counts.push(keeper.choose(view, &USUAL, (SUN, 0.6), people.iter().copied()).len());
        }
        // From the first one on, and it stays so.
        assert!(counts.iter().all(|count| (12..36).contains(count)), "{counts:?}");
    }

    #[test]
    fn the_player_has_the_best_shadow_wherever_he_is() {
        let (camera, mut people) = (camera(), people(3, 30.0));
        people[2].is_player = true;
        let chosen =
            Keeper::default().choose((&camera, WIDE), &USUAL, (SUN, 1.0), people.iter().copied());
        assert_eq!(chosen.iter().map(|own| own.caster.who).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!([chosen[1].strength, chosen[2].strength], [[0.0, 1.0], [1.0, 0.0]]);
        // Behind the camera, with the sun before it.
        people.truncate(1);
        people[0].place.y = -20.0;
        let seen = |sun: Vec3| {
            let view = (&camera, WIDE);
            Keeper::default().choose(view, &USUAL, (sun, 1.0), people.iter().copied()).len()
        };
        assert_eq!([seen(SUN), seen(-SUN + Vec3::Z * 1.6)], [0, 0]);
    }

    #[test]
    fn a_picture_stays_until_its_time_is_over() {
        let (camera, people) = (camera(), people(2, 1.0));
        let mut keeper = Keeper::default();
        let mut names = |time: f32, people: &[Caster]| {
            let chosen = keeper.choose((&camera, WIDE), &USUAL, (SUN, 1.0), people.iter().copied());
            let shades = keeper.shades(&chosen, &USUAL, time, &[[0; 3]; 2]);
            shades.iter().map(|own| (own.slot, own.name)).collect::<Vec<_>>()
        };
        let first = names(1.0, &people);
        assert_eq!((first.len(), first[0].0, first[1].0), (2, 0, 1));
        assert_eq!(names(1.0, &people), first);
        // At 4 metres there are some 12 pictures in a second.
        let later = names(1.2, &people);
        assert!(later[0].1 > first[1].1 && later[1].1 > later[0].1);
        assert_eq!(names(1.25, &people), later);
        assert_eq!([later[0].0, later[1].0], [0, 1]);
        // Whoever comes next takes the place of the one who has gone.
        let other = [people[1], Caster { name: 9, ..people[0] }];
        let slots: Vec<u32> = names(1.26, &other).iter().map(|own| own.0).collect();
        assert_eq!(slots, [0, 1]);
    }

    #[test]
    fn the_same_course_has_its_pictures_at_the_same_moments() {
        let (camera, people) = (camera(), people(12, 1.0));
        let course = || {
            let mut keeper = Keeper::default();
            let mut moment = |step: usize| {
                let people = people.iter().copied();
                let chosen = keeper.choose((&camera, WIDE), &USUAL, (SUN, 1.0), people);
                let time = step as f32 / 60.0;
                keeper
                    .shades(&chosen, &USUAL, time, &[[0; 3]; 12])
                    .iter()
                    .map(|own| own.name)
                    .collect()
            };
            let names: Vec<Vec<u64>> = (0..60).map(&mut moment).collect();
            let first = names[0][0];
            names
                .into_iter()
                .map(|own| own.into_iter().map(|name| name - first).collect())
                .collect()
        };
        let (one, other): (Vec<Vec<u64>>, Vec<Vec<u64>>) = (course(), course());
        assert!(one == other && one[0] != one[59]);
    }
}
