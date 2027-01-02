//! Hands the people whom others move over to the graphics card, which puts them together.

use crate::{
    detail::Eye,
    resources::Loaded,
    stage::{Anchor, Dressed},
};
use glam::{Affine3A, Quat, Vec4};
use openwarband_render::{
    Affine, Bone, CROWD_JOINTS, CROWD_PIECES, CrowdBones, CrowdFrame, CrowdPart, Renderer, Stance,
};
use rayon::prelude::*;
use std::sync::Arc;

/// Lets the graphics card know what somebody has on. What it cannot put where it belongs is left to the processor, such as
/// glass and whatever an author paints.
pub(crate) fn join(renderer: &mut Renderer, person: &mut Dressed, loaded: &Loaded) {
    let bones = person.figure.skeleton.bones.len();
    if person.given.is_none() || bones > CROWD_JOINTS || person.pieces.len() > CROWD_PIECES {
        return;
    }
    let mut parts = vec![];
    for (number, piece) in (0..).zip(&mut person.pieces) {
        let all = || piece.levels.iter().flat_map(|(_, parts)| parts);
        let fits = |material| renderer.fits_crowd(loaded.materials[material as usize]);
        if !all().all(|(_, draw)| fits(draw.material.0)) {
            continue;
        }
        let numbers: Vec<_> = piece.levels.iter().map(|(number, _)| *number).collect();
        // A script may have said at which level it is always drawn.
        let asked = usize::from(piece.level).checked_sub(1);
        let only = asked.map(|asked| numbers.iter().rposition(|own| *own <= asked).unwrap_or(0));
        for (at, ((_, own), levels)) in piece.levels.iter().zip(ranges(&numbers)).enumerate() {
            if only.is_some_and(|only| only != at) {
                continue;
            }
            let levels = if only.is_some() { [0, u8::MAX] } else { levels };
            parts.extend(own.iter().map(|(anchor, draw)| {
                let sphere = loaded.spheres[draw.mesh.0 as usize];
                CrowdPart {
                    mesh: loaded.meshes[draw.mesh.0 as usize],
                    material: loaded.materials[draw.material.0 as usize],
                    hangs: match anchor {
                        Anchor::Skeleton => None,
                        Anchor::Bone(bone, offset) => Some((*bone as u32, (*offset).into())),
                    },
                    bends: draw.joints.count > 0,
                    color: draw.color,
                    uv_offset: draw.uv_offset,
                    sphere: sphere.center.extend(sphere.radius).into(),
                    levels,
                    piece: number,
                }
            }));
        }
        piece.on_card = true;
    }
    if parts.is_empty() {
        return;
    }
    // From the model at rest to each bone.
    let rest: Vec<_> = person.figure.skeleton.joints(&vec![Affine3A::IDENTITY; bones]).collect();
    // What hangs from a bone is seen from there, and the graphics card only has the bone together with the way to it.
    for part in &mut parts {
        if let Some((bone, offset)) = &mut part.hangs {
            *offset = (rest[*bone as usize].inverse() * Affine3A::from(*offset)).into();
        }
    }
    let rest: Vec<_> = rest.into_iter().map(Affine::from).collect();
    person.member = renderer.add_member(&rest, &parts).unwrap_or_else(|error| {
        // It is only slower without.
        eprintln!(
            "the graphics card cannot put a crowd together, and the processor does it: {error}"
        );
        None
    });
    if person.member.is_none() {
        person.pieces.iter_mut().for_each(|piece| piece.on_card = false);
    }
    person.is_whole = person.pieces.iter().all(|piece| piece.on_card);
}

/// For each level of detail that there is, by their numbers, those for which it stands: from the first one on and below
/// the second.
fn ranges(numbers: &[usize]) -> impl Iterator<Item = [u8; 2]> {
    let next = numbers.iter().skip(1).map(Some).chain([None]);
    numbers.iter().zip(next).enumerate().map(|(at, (own, next))| {
        let from = if at == 0 { 0 } else { *own as u8 };
        [from, next.map_or(u8::MAX, |next| *next as u8)]
    })
}

/// Between two transforms that are close to each other.
pub(crate) fn mix(from: &Affine, to: &Affine, share: f32) -> Affine {
    if from == to {
        return *to;
    }
    let row = |n: usize| Vec4::from_array(from.0[n]).lerp(Vec4::from_array(to.0[n]), share);
    Affine([0, 1, 2].map(|n| row(n).to_array()))
}

/// People whom one core takes at a time.
const AT_ONCE: usize = 256;

/// Those of a picture whom the graphics card puts together.
#[derive(Default)]
pub(crate) struct Gathered {
    stances: Vec<Stance>,
    /// For each of them the poses between which he is, and how far he had come from the one to the other in the moment
    /// before.
    poses: Vec<[Arc<Vec<Affine3A>>; 2]>,
    shares: Vec<f32>,
}

impl Gathered {
    pub fn gather(&mut self, people: &[Dressed], eye: Option<Eye>) {
        let found = people.par_chunks(AT_ONCE).map(|some| {
            let mut own = Self::default();
            own.stances.reserve(some.len());
            own.poses.reserve(some.len());
            some.iter().for_each(|person| own.take(person, eye));
            own
        });
        let found: Vec<Self> = found.collect();
        self.clear();
        for mut some in found {
            self.stances.append(&mut some.stances);
            self.poses.append(&mut some.poses);
            self.shares.append(&mut some.shares);
        }
    }

    pub fn clear(&mut self) {
        self.stances.clear();
        self.poses.clear();
        self.shares.clear();
    }

    /// Takes somebody in, if he is to be seen and the graphics card puts him together.
    fn take(&mut self, person: &Dressed, eye: Option<Eye>) {
        let (Some(member), Some(given)) = (person.member, &person.given) else { return };
        let Some(now) = &given.now else { return };
        let level = match now.level.checked_sub(1) {
            Some(level) => level,
            None => eye.map_or(0, |eye| eye.level(now.place.translation.into())) as u8,
        };
        self.stances.push(Stance {
            member,
            place: now.place.into(),
            place_before: given.before.as_ref().unwrap_or(now).place.into(),
            poses: given.names,
            share: now.share,
            hidden: given.hidden.unwrap_or(0),
            level,
        });
        self.poses.push(now.poses.clone());
        self.shares.push(given.share_before());
    }

    /// Everybody on the way from the moment before to this one: so much of it now, and in the picture before.
    pub fn between(&self, [now, was]: [f32; 2], out: &mut Vec<Stance>) {
        let all = self.stances.par_iter().zip(&self.shares).with_min_len(AT_ONCE);
        let stances = all.map(|(own, share)| Stance {
            place: mix(&own.place_before, &own.place, now),
            place_before: mix(&own.place_before, &own.place, was),
            share: share * (1.0 - now) + own.share * now,
            ..*own
        });
        stances.collect_into_vec(out);
    }

    pub fn frame(&self) -> Option<CrowdFrame<'_>> {
        let is_empty = self.stances.is_empty();
        (!is_empty).then_some(CrowdFrame { stances: &self.stances, bones: self })
    }
}

impl CrowdBones for Gathered {
    fn write(&self, stance: usize, pose: usize, to: &mut [Bone]) {
        let bones = self.poses[stance][pose].iter();
        for (to, bone) in to.iter_mut().zip(bones) {
            *to = Bone::new(Quat::from_mat3a(&bone.matrix3), bone.translation.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        army,
        scene::{Army, Person, Scene, View},
        stage::{Figure, Stage, Stand},
    };
    use glam::Vec3;
    use openwarband_assets::Library;
    use openwarband_render::{Api, DeviceOptions, MemberId, TargetDesc, TargetFormat};
    use openwarband_table::{By, Parameters};
    use openwarband_visuals::PARAMETERS;

    #[test]
    fn a_picture_between_two_moments_shows_everybody_between_his_places() {
        let at = |x: f32| Affine::from(Affine3A::from_translation(Vec3::X * x));
        let stance = Stance {
            member: MemberId::default(),
            place: at(2.0),
            place_before: at(1.0),
            poses: [4, 5],
            share: 0.75,
            hidden: 0,
            level: 0,
        };
        let gathered = Gathered {
            stances: vec![stance; 3],
            poses: vec![Default::default(); 3],
            shares: vec![0.5; 3],
        };
        let mut out = vec![];
        // The picture before lay in the moment before this one.
        gathered.between([0.5, -0.5], &mut out);
        let Stance { place, place_before, share, poses, .. } = out[2];
        assert_eq!((out.len(), place, place_before), (3, at(1.5), at(0.5)));
        assert_eq!((share, poses), (0.625, [4, 5]));
    }

    #[test]
    fn each_level_stands_for_those_up_to_the_next_one() {
        // A level that is missing is the next finer one.
        let all: Vec<_> = ranges(&[0, 1, 3]).collect();
        assert_eq!(all, [[0, 1], [1, 3], [3, 255]]);
    }

    /// Five pictures of people on their way from pose to pose. Once there are lamps with shadows, the processor puts
    /// everybody together, and without lamps nothing else changes with that.
    fn pictures(library: &Library, api: Api, people: &[Person], by_hand: bool) -> Vec<Vec<u8>> {
        let size = [640, 360];
        let scene = Scene {
            size,
            camera: View { fov: 60.0, far: 300.0, near: 0.1, ..Default::default() },
            // Those in front are drawn in full, and those behind at the third level.
            detail: Some(0.5),
            ..Default::default()
        };
        let options = DeviceOptions { api, validation: true, steady: true, ..Default::default() };
        let mut renderer = Renderer::new(&options).unwrap();
        assert!(renderer.adapter().validation, "{api:?} validation is not on, see README.md");
        let mut stage = Stage::new(&mut renderer, library, &scene).unwrap();
        stage.scene.camera.look([0.0, -9.0, 3.0], [0.0, 1.0, -0.15]);
        let mut parameters = Parameters::of(&PARAMETERS);
        parameters.set(By::Player, "lamps.brightest", 1.0).unwrap();
        parameters.set(By::Player, "lamps.shadows", if by_hand { 1.0 } else { 0.0 }).unwrap();
        stage.follow(&parameters);
        let mut clips = Default::default();
        let figures: Vec<_> =
            people.iter().map(|own| Figure::new(library, &mut clips, own).unwrap()).collect();
        for (number, (person, figure)) in people.iter().zip(&figures).enumerate() {
            let places = (0..person.items.len()).collect();
            stage.bring(number, person, places, figure.skeleton.bones.len()).unwrap();
        }
        assert!(stage.supply(&mut renderer, None).unwrap());
        let joined = stage.content().people_on_card();
        assert!(joined * 10 > people.len() * 9, "{joined} of {} are in the crowd", people.len());
        let poses =
            |at: f32| -> Vec<_> { figures.iter().map(|own| Arc::new(own.pose(at))).collect() };
        let poses = [0.0, 0.2, 0.4].map(poses);
        let desc = TargetDesc { size, format: TargetFormat::Rgba8, shared: false };
        let target = renderer.create_target(&desc).unwrap();
        let draw = |index: u32| {
            let (pose, share) = (index as usize / 3, (index % 3) as f32 / 3.0);
            stage.stand(|number, places, own| {
                let moved = Affine3A::from_translation(glam::Vec3::Y * index as f32 * 0.02);
                let things = |keeps: fn(usize) -> bool| move |at: &usize| keeps(number + at);
                *own = Stand {
                    place: moved * figures[number].transform,
                    poses: [pose, pose + 1].map(|pose| poses[pose][number].clone()),
                    share,
                    put_away: (0..places.len()).filter(things(|n| n.is_multiple_of(3))).collect(),
                    left: vec![i32::MAX; places.len()],
                    headless: number == 0,
                    hidden: if number % 7 == 1 { 1 << 4 } else { 0 },
                    level: if number % 5 == 1 { (number % 4) as u8 } else { 0 },
                    ..Stand::default()
                };
                // Somebody is not seen for a while.
                number != 3 || !(1..3).contains(&index)
            });
            let time = |index: u32| index as f32 / 60.0;
            let before = index.checked_sub(1).map(time);
            stage.render(&mut renderer, target, index, time(index), before).unwrap();
            renderer.read(target).unwrap()
        };
        let pictures = (0..5).map(draw).collect();
        stage.destroy(&mut renderer).unwrap();
        assert_eq!(renderer.messages(), [""; 0]);
        pictures
    }

    fn check(api: Api) {
        let game = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME");
        let library = Library::open(game.as_ref(), "Native").unwrap();
        let army = Army { soldiers: 150, position: Some([0.0, 6.0]), ..Default::default() };
        let mut people = army::muster(&library, None, &army).unwrap();
        let horses = people.iter().skip(2).step_by(10).map(|rider| Person {
            horse: true,
            items: vec!["itm_warhorse".into()],
            action: String::new(),
            ..rider.clone()
        });
        let horses: Vec<_> = horses.collect();
        people.extend(horses);
        let [wanted, got] = [true, false].map(|own| pictures(&library, api, &people, own));
        for (index, (wanted, got)) in wanted.iter().zip(&got).enumerate() {
            let apart = wanted.iter().zip(got).map(|(a, b)| a.abs_diff(*b));
            let far = apart.clone().filter(|apart| *apart > 8).count();
            println!(
                "{index}: {} bytes differ, {far} by more than 8",
                apart.filter(|a| *a > 0).count()
            );
            // Shadows that somebody throws on himself hang on the last bits of where he is.
            assert!(far * 1000 < wanted.len(), "picture {index}");
            let sky = wanted.as_chunks::<4>().0;
            let people = sky.iter().filter(|pixel| **pixel != sky[0]).count();
            assert!(people * 5 > sky.len(), "there are people to be seen");
        }
    }

    #[test]
    #[ignore = "needs OPENWARBAND_GAME and a graphics card"]
    fn soldiers_look_the_same_whoever_puts_them_together() {
        check(Api::Vulkan);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "needs OPENWARBAND_GAME and a graphics card"]
    fn soldiers_look_the_same_whoever_puts_them_together_on_direct3d() {
        check(Api::Direct3d11);
    }
}
