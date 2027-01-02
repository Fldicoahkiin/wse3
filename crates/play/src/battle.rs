//! The mission of the module that is played: the keys of the player, and where everybody is in a picture.

use crate::{
    Scene, ShapeId, Walker, World,
    plugin::Shared,
    scene::{Body, GROUND_PART, Pace},
};
use glam::{Affine3A, DVec3, Mat3, Vec2, Vec3};
use openwarband_mission::{
    AgentId, Attack, Carry, Control, Footing, Frame, Kind, Look, Mission, Paints, Paths, Pose,
    Rest, Rulebook, STEP, Standing, Thing, ThingId, Touch, Under, WEAPON_SLOTS, Walk, Way,
    each_hard, each_mut,
    melee::{self, Chooses},
    walking,
};
use openwarband_script::{Keys, Machine, Pressed, Stage};
use openwarband_words::{Words, say};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
    sync::Arc,
};

/// What the keys do, by `gk_` in `header_triggers.py`. Which keys these are is up to the player.
mod does {
    pub const AHEAD: i64 = 0;
    pub const BACK: i64 = 1;
    pub const LEFT: i64 = 2;
    pub const RIGHT: i64 = 3;
    pub const USE: i64 = 4;
    pub const JUMP: i64 = 5;
    pub const ATTACK: i64 = 6;
    pub const DEFEND: i64 = 7;
    pub const KICK: i64 = 8;
    pub const TURN_WEAPON: i64 = 9;
    pub const FIRST_WEAPON: i64 = 10;
    pub const NEXT_WEAPON: i64 = 14;
    pub const SHIELD: i64 = 15;
    pub const DROP: i64 = 16;
    pub const SHEATHE: i64 = 17;
    pub const LEAVE: i64 = 18;
    pub const ORDERS: i64 = 22;
    pub const INVENTORY: i64 = 44;
}

/// Keys that answer a question: Enter and Escape.
const YES: i64 = 0x1c;
const NO: i64 = 0x01;

/// How much more it counts that the mouse goes up or down than that it goes aside, when the player chooses from where he
/// strikes: `control_mouse_movement_y_scale` in `rgl_config.txt`.
const UPRIGHT: f32 = 1.5;

/// Somebody at one moment: his place in the scene, and each of his bones as seen from there.
#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    pub place: Affine3A,
    pub bones: Vec<Affine3A>,
}

/// Somebody between two steps.
#[derive(Debug)]
struct Shown {
    /// In the step before, and now.
    places: [Affine3A; 2],
    /// His bones in the pose before, and in the last one.
    poses: [Arc<Vec<Affine3A>>; 2],
    /// The step of the last pose, and how many steps he takes from the one before to it.
    posed: u64,
    takes: u64,
    /// What he was doing in it and where he looked, if nothing of him moved any more.
    still: Option<([Rest; 2], Vec2)>,
}

impl Shown {
    /// The same one in a new pose, which he gets to in the steps from this one on.
    fn pose(&mut self, bones: Vec<Affine3A>, step: u64, takes: u64) {
        self.poses.swap(0, 1);
        self.poses[1] = Arc::new(bones);
        (self.posed, self.takes) = (step, takes);
    }

    /// The same one in the pose that he has already.
    fn stay(&mut self, step: u64) {
        self.poses[0] = self.poses[1].clone();
        (self.posed, self.takes) = (step, 1);
    }

    /// Where he is `part` of the way from the step before to this one.
    fn stand(&self, step: u64, part: f32) -> Between<'_> {
        let [before, now] = &self.places;
        let share = ((step - self.posed) as f32 + part) / self.takes as f32;
        Between { place: between(before, now, part), poses: &self.poses, share }
    }
}

/// Somebody on his way from one pose to the next.
#[derive(Clone, Copy, Debug)]
pub struct Between<'w> {
    pub place: Affine3A,
    /// His bones in both, as seen from `place`. A pose stays the same list for as long as he has it.
    pub poses: &'w [Arc<Vec<Affine3A>>; 2],
    /// How far he has come from the one to the other.
    pub share: f32,
}

impl From<Between<'_>> for Stand {
    fn from(Between { place, poses: [from, to], share }: Between) -> Self {
        let bones = from.iter().zip(&**to).map(|(a, b)| between(a, b, share)).collect();
        Self { place, bones }
    }
}

/// Everybody of a mission as he is seen. Many cores can ask at once.
#[derive(Clone, Copy)]
pub struct Crowd<'w> {
    mission: &'w Mission,
    shown: &'w [(Pose, Option<Shown>)],
    steps: u64,
    /// Whose eyes the picture is seen through.
    eyes_of: Option<AgentId>,
}

impl Crowd<'_> {
    /// Where somebody is, `part` of the way from the step before to this one. Nothing if he is not to be seen.
    pub fn stand(&self, agent: AgentId, part: f64) -> Option<Between<'_>> {
        let own = self.shown.get(agent)?.1.as_ref()?;
        let is_seen = self.mission.agents.is_seen(agent, self.mission.time);
        is_seen.then(|| own.stand(self.steps, part as f32))
    }

    /// The level of detail that somebody is always drawn at, or 0, and a bit for each of his meshes, by `bmm_`, that is
    /// not to be seen.
    pub fn drawn_as(&self, agent: AgentId) -> (u8, u32) {
        self.mission.agents.extras(agent).map_or((0, 0), |own| {
            let hidden = own.meshes.iter().filter(|(_, mesh)| mesh.hidden);
            (own.level, hidden.fold(0, |all, (number, _)| all | 1 << number))
        })
    }

    /// The horse that somebody rides.
    pub fn horse(&self, agent: AgentId) -> Option<AgentId> {
        self.mission.agents.riding.get(agent)?.horse
    }

    /// Whether it is the player, or the horse that he rides.
    pub fn is_player(&self, agent: AgentId) -> bool {
        let player = self.mission.player;
        player == Some(agent) || player.is_some_and(|player| self.horse(player) == Some(agent))
    }

    /// Whether the picture shows what he sees, and not his head.
    pub fn sees_through(&self, agent: AgentId) -> bool {
        self.eyes_of == Some(agent)
    }

    /// How many are left of what somebody has at this place, if it is shot or thrown.
    pub fn left(&self, agent: AgentId, place: usize) -> i32 {
        let gear = self.mission.agents.gear.get(agent);
        let item = gear.and_then(|gear| gear.items.get(place)?.as_ref());
        item.map_or(i32::MAX, |item| item.ammo)
    }

    /// Whether somebody wears or holds what is at this place among his things.
    pub fn shows(&self, agent: AgentId, place: usize) -> bool {
        if agent >= self.mission.agents.len() {
            return false;
        }
        let hands = self.mission.seen_in_hands(agent);
        let held = hands.iter().flatten().any(|held| usize::from(*held) == place);
        let items = &self.mission.agents.gear[agent].items;
        items.get(place).is_some_and(Option::is_some) && (place >= WEAPON_SLOTS || held)
    }
}

/// Metres from the eye after which a pose lasts for one more step, and how many steps it lasts at most. Nobody
/// sees from there that the bones move less often than the body.
const POSE_LASTS: (f32, u64) = (40.0, 4);

/// What somebody looks like.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Soldier {
    pub agent: AgentId,
    /// The number of his skin in `skins.txt`.
    pub skin: usize,
    pub is_horse: bool,
    /// The numbers of his face.
    pub face: [u64; 4],
    /// What he wears, his weapons and his shield, by the names in `item_kinds1.txt`, each with its place among
    /// his things.
    pub items: Vec<(usize, String)>,
    /// Frames of the meshes that scripts have given another shape, by `bmm_`.
    pub frames: Vec<(u8, i32)>,
}

/// A thing that is not as in the file of its scene any more.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved<'a> {
    /// Its place in the file, or behind that.
    pub thing: ThingId,
    /// Nothing if it is not seen.
    pub look: Option<Look<'a>>,
    /// The frame of its mesh, and other materials for its parts.
    pub frame: Option<i32>,
    pub paints: &'a Paints,
    pub place: Affine3A,
    /// The level of detail that it is always drawn at, or 0.
    pub level: u8,
}

/// Something that flies or lies around in a mission.
#[derive(Clone, Debug, PartialEq)]
pub struct Flying<'a> {
    /// What it is, by the names in `item_kinds1.txt`.
    pub item: &'a str,
    /// It points along Y.
    pub place: Affine3A,
}

#[derive(Debug, Default)]
pub struct Battle {
    /// What missions need to know about the module. Without it, none can begin.
    pub rules: Option<Arc<Rulebook>>,
    /// The corners of the scene.
    pub bounds: [Vec2; 2],
    /// Where soldiers can walk in it.
    pub paths: Arc<Paths>,
    furniture: Furniture,
    /// Everybody as he is shown. Whoever is not there is not.
    shown: Vec<(Pose, Option<Shown>)>,
    /// How many steps have been shown.
    steps: u64,
    /// Where the last picture was seen from.
    eye: Option<Vec3>,
    /// How the mouse has moved lately, to the right and down.
    swipe: Vec2,
    /// Steps for which it has not moved.
    still: u32,
    way: Option<Way>,
}

/// What stops people at the things of a scene.
#[derive(Debug, Default)]
struct Furniture {
    /// The shape of the scene with everything that its file lists.
    shape: Option<ShapeId>,
    things: Vec<Standing>,
    /// The corners of the triangles of each prop, by its number in the module.
    bodies: Arc<Vec<Vec<Vec3>>>,
    /// Metres from the middle of each of them to its farthest corner.
    reaches: Vec<f32>,
    /// Those of them that somebody has needed, ready to stand anywhere.
    ready: HashMap<usize, Body>,
    /// Those that are not as in the file any more, with how often they had changed and their own shapes.
    changed: BTreeMap<ThingId, (u32, Option<Own>)>,
    /// Triangles of all of these shapes.
    triangles: usize,
    /// Some did not fit in any more.
    pub too_many: bool,
}

/// A thing that has its own shape.
#[derive(Clone, Copy, Debug)]
struct Own {
    shape: ShapeId,
    triangles: usize,
}

/// Triangles of things that are not where the file has them, which may stop somebody at once.
const MOST_TRIANGLES: usize = 1 << 22;

impl Furniture {
    /// Takes the shapes of the mission before away.
    fn clear(&mut self, scene: &mut Scene) {
        for (thing, (_, own)) in std::mem::take(&mut self.changed) {
            self.take_away(scene, own);
            if let Some(shape) = self.shape {
                scene.hide_part(shape, part(thing), false);
            }
        }
        self.too_many = false;
    }

    fn take_away(&mut self, scene: &mut Scene, own: Option<Own>) {
        if let Some(Own { shape, triangles }) = own {
            scene.remove_shape(shape);
            self.triangles -= triangles;
        }
    }

    /// Brings what stops people up to where the things of a mission are.
    fn settle(&mut self, scene: &mut Scene, mission: &Mission) {
        for (id, thing) in mission.things.iter().filter(|(_, thing)| thing.changes > 0) {
            let known = self.changed.get(&id).copied();
            if known.is_some_and(|(changes, _)| changes == thing.changes) {
                continue;
            }
            match known {
                Some((_, own)) => self.take_away(scene, own),
                None => self.shape.into_iter().for_each(|s| scene.hide_part(s, part(id), true)),
            }
            let own =
                if thing.there && thing.solid { self.stand(scene, mission, id) } else { None };
            self.changed.insert(id, (thing.changes, own));
        }
    }

    /// The corners of the triangles of a prop where it is now.
    fn corners<'a>(
        &'a self,
        mission: &Mission,
        id: ThingId,
    ) -> Option<impl Iterator<Item = Vec3> + use<'a>> {
        let thing = mission.things.get(id).filter(|thing| thing.there && thing.solid)?;
        let kind = usize::try_from(thing.kind).ok().filter(|_| thing.sort.is_prop())?;
        let Frame { at, axes } = thing.frame();
        let axes = axes * Mat3::from_diagonal(thing.scale);
        Some(self.bodies.get(kind)?.iter().map(move |corner| at + axes * *corner))
    }

    /// Whether an edge of one prop goes through a surface of the other, or the other way round. All looks at
    /// props, corners and triangles come out of `most`, and the second answer is how many there were.
    fn meets(
        &self,
        scene: &Scene,
        mission: &Mission,
        one: ThingId,
        other: Option<ThingId>,
        most: u64,
    ) -> (bool, u64) {
        let (begun, counted) = (scene.looked(), Cell::new(0u64));
        let looked = || counted.get() + (scene.looked() - begun);
        let count = |more: usize| counted.set(counted.get() + more as u64);
        let has_left = || looked() < most;
        // The triangles of a prop, and the box around them.
        let gather = |id: ThingId| {
            let room = usize::try_from(most.saturating_sub(looked())).unwrap_or(usize::MAX);
            let corners: Vec<Vec3> = self.corners(mission, id)?.take(room).collect();
            count(corners.len());
            let around = corners.iter().fold([Vec3::MAX, Vec3::MIN], |[low, high], corner| {
                [low.min(*corner), high.max(*corner)]
            });
            Some((corners, around))
        };
        let apart = |a: &[Vec3; 2], b: &[Vec3; 2]| {
            a[0].cmpgt(b[1] + 0.01).any() || b[0].cmpgt(a[1] + 0.01).any()
        };
        let cuts = |corners: &[Vec3], surface: ThingId, around: &[Vec3; 2]| {
            corners.as_chunks::<3>().0.iter().any(|&[a, b, c]| {
                let own = [a.min(b).min(c), a.max(b).max(c)];
                count(1);
                !apart(&own, around)
                    && [(a, b), (b, c), (c, a)].iter().any(|(from, to)| {
                        let way = (to - from).as_dvec3();
                        has_left() && scene.ray_at(part(surface), from.as_dvec3(), way).is_some()
                    })
            })
        };
        let Some((own, around)) = gather(one) else { return (false, looked()) };
        let meets = |other: ThingId| {
            let Some((theirs, box_of_them)) = gather(other).filter(|_| other != one) else {
                return false;
            };
            !apart(&around, &box_of_them)
                && (cuts(&own, other, &box_of_them) || cuts(&theirs, one, &around))
        };
        if let Some(other) = other {
            return (meets(other), looked());
        }
        // Nobody else than those whose reach comes near enough.
        let middle = (around[0] + around[1]) / 2.0;
        let reach = around[0].distance(around[1]) / 2.0;
        count(mission.things.len());
        let is_near = |thing: &Thing| {
            let kind = usize::try_from(thing.kind).ok();
            let theirs = kind.and_then(|kind| self.reaches.get(kind)).copied().unwrap_or(0.0);
            let theirs = theirs * thing.scale.abs().max_element();
            thing.there && thing.sort.is_prop() && thing.at.at.distance(middle) < reach + theirs
        };
        let near = mission.things.iter().filter(|(_, thing)| is_near(thing));
        let found = near.map(|(id, _)| id).take_while(|_| has_left()).any(meets);
        (found, looked())
    }

    /// Takes the triangles of each kind of prop, and how far each of them reaches from its middle.
    fn know(&mut self, bodies: Arc<Vec<Vec<Vec3>>>) {
        let reach =
            |corners: &Vec<Vec3>| corners.iter().map(|own| own.length()).fold(0.0, f32::max);
        self.reaches = bodies.iter().map(reach).collect();
        self.bodies = bodies;
    }

    /// Gives a prop its own shape, if anybody is stopped by it.
    fn stand(&mut self, scene: &mut Scene, mission: &Mission, id: ThingId) -> Option<Own> {
        let thing = mission.things.get(id).filter(|thing| thing.sort.is_prop())?;
        let kind = usize::try_from(thing.kind).ok()?;
        let corners = self.bodies.get(kind).filter(|corners| !corners.is_empty())?;
        let body = self.ready.entry(kind).or_insert_with(|| {
            let name = mission.rules.props.get(kind).map_or("", |kind| &kind.id);
            Body::new(corners, scene.material_id(name))
        });
        let triangles = body.triangles();
        if self.triangles + triangles > MOST_TRIANGLES {
            self.too_many = true;
            return None;
        }
        self.triangles += triangles;
        let Frame { at, axes } = thing.frame();
        let at = Affine3A::from_mat3_translation(axes * Mat3::from_diagonal(thing.scale), at);
        Some(Own { shape: scene.place(body, at, part(id)), triangles })
    }
}

/// The part of a shape that belongs to a thing.
fn part(thing: ThingId) -> u32 {
    GROUND_PART + 1 + thing as u32
}

/// People of a mission walk in the scene as everybody else does.
pub(crate) struct Walkable<'a>(pub &'a Scene);

impl openwarband_mission::Ground for Walkable<'_> {
    fn changes(&self) -> Option<u64> {
        Some(self.0.changes())
    }

    fn walk(&self, walk: &Walk) -> Footing {
        let (scene, foot) = (self.0, walk.foot.as_dvec3());
        let size = f64::from(walk.size);
        let walker = match walk.points {
            Some(yaw) => Walker::horse(size, Vec2::from_angle(yaw).perp().as_dvec2()),
            None => Walker::person(size),
        };
        let pace = Pace {
            climbs: f64::from(walking::CLIMBS * walk.seconds),
            drops: f64::from(walking::steps_down(walk.speed, walk.seconds)),
            gets_out: f64::from(walking::GETS_OUT * walk.seconds),
            floats: walk.floats,
        };
        let to = scene.stride(foot, &walker, walk.way.as_dvec3(), &pace);
        let stand = |foot: DVec3, ground: Option<crate::scene::Ground>| Footing {
            at: foot.as_vec3(),
            under: ground.map(|ground| Under {
                normal: ground.normal.as_vec3(),
                thing: ground.part.checked_sub(GROUND_PART + 1).map(|thing| thing as ThingId),
                is_terrain: ground.part == GROUND_PART,
            }),
            is_deep: false,
        };
        let below = |far: f32| scene.ground(to.foot, far.into());
        let [cliff, deep, _] = walking::CLIFF;
        let is_over = to.ground.is_none() && !walk.floats;
        let shuns = |water: f32| {
            let bottom = f64::from(water - deep);
            let under = if is_over { below(cliff) } else { to.ground };
            // Whoever is too deep in the water already may go where he wants to.
            under.map_or(is_over, |under| under.height < bottom && foot.z >= bottom)
        };
        if walk.shuns.is_some_and(shuns) {
            return stand(foot, scene.ground(foot + DVec3::Z * 0.1, 0.2));
        }
        let is_deep = is_over && below(walking::TOO_HIGH).is_none();
        Footing { is_deep, ..stand(to.foot, to.ground) }
    }

    fn walk_all(&self, walks: &[Walk]) -> Vec<Footing> {
        each_hard(walks, |walk| self.walk(walk))
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        let hit = self.0.ray(from.as_dvec3(), (to - from).as_dvec3())?;
        let thing = hit.part.checked_sub(GROUND_PART + 1).map(|thing| thing as ThingId);
        Some(Touch { at: hit.point.as_vec3(), normal: hit.normal.as_vec3(), thing })
    }

    fn touch_all(&self, lines: &[[Vec3; 2]]) -> Vec<Option<Touch>> {
        each_hard(lines, |[from, to]| self.touches(*from, *to))
    }

    fn looked(&self) -> u64 {
        self.0.looked()
    }

    fn terrain(&self, at: Vec2) -> Option<f32> {
        const HIGH: f64 = 10_000.0;
        let from = at.extend(0.0).as_dvec3() + DVec3::Z * HIGH;
        let hit = self.0.ray_at(GROUND_PART, from, DVec3::NEG_Z * HIGH * 2.0)?;
        Some(hit.point.z as f32)
    }
}

impl Battle {
    /// Lets people be stopped by the things of the mission where these are now.
    /// The answer is false when some do not fit in any more, once.
    pub(crate) fn settle(&mut self, scene: &mut Scene, mission: &Mission) -> bool {
        let before = self.furniture.too_many;
        self.furniture.settle(scene, mission);
        before || !self.furniture.too_many
    }

    /// What the player wants to do, from the keys that are down and from where he looks.
    pub(crate) fn steer(&mut self, mission: &mut Mission, keys: &Keys, mouse: Vec2, look: Vec2) {
        let went = mouse * Vec2::new(1.0, UPRIGHT);
        self.swipe = melee::sweeps(self.swipe, went, self.still);
        self.still = if mouse == Vec2::ZERO { self.still.saturating_add(1) } else { 0 };
        let Some(player) = mission.player.filter(|id| mission.agents.is_alive(*id)) else { return };
        if !mission.agents.minds[player].steered {
            return;
        }
        let both = |more: i64, less: i64| {
            f32::from(u8::from(keys.acts(more))) - f32::from(u8::from(keys.acts(less)))
        };
        let go = Vec2::new(both(does::RIGHT, does::LEFT), both(does::AHEAD, does::BACK));
        self.way = match keys.acts(does::ATTACK) {
            // The way is chosen when the button goes down, and stays until it is let go.
            true => self.way.or_else(|| Some(self.strikes(mission, player))),
            false => None,
        };
        let parry = keys.acts(does::DEFEND).then(|| threat(mission, player));
        // On a horse the keys pull it to a side, and he looks wherever he wants to.
        let uses = keys.acts(does::USE);
        let place = (0..4).find(|place| keys.clicks(does::FIRST_WEAPON + place));
        let others = [
            (does::NEXT_WEAPON, Carry::Next),
            (does::SHIELD, Carry::Shield),
            (does::SHEATHE, Carry::Sheathe),
            (does::TURN_WEAPON, Carry::Turn),
            (does::DROP, Carry::Drop),
        ];
        let other = others.into_iter().find(|(key, _)| keys.clicks(*key)).map(|(_, carry)| carry);
        let control = Control {
            go,
            look,
            attack: self.way,
            parry,
            uses,
            jumps: keys.clicks(does::JUMP),
            kicks: keys.clicks(does::KICK),
            carries: place.map(|place| Carry::Take(place as u8)).or(other),
            ..Control::default()
        };
        mission.agents.controls[player] = control;
    }

    /// The way that the mouse has gone, if he can strike that way with what he holds.
    fn strikes(&self, mission: &Mission, player: AgentId) -> Way {
        let wanted = melee::chooses(Chooses::ByMouse { went: self.swipe, turned: false });
        let can = mission.ways(player);
        // What the weapon cannot do is a thrust instead, or else a strike from above.
        [wanted, Way::Thrust, Way::Over]
            .into_iter()
            .find(|way| can.contains(way))
            .or(can.first().copied())
            .unwrap_or(wanted)
    }

    /// Notes where everybody is after a step.
    pub(crate) fn show(&mut self, mission: &Mission) {
        let agents = &mission.agents;
        self.steps += 1;
        let (steps, eye) = (self.steps, self.eye);
        self.shown.resize_with(agents.len(), Default::default);
        each_mut(&mut self.shown, |id, (pose, shown)| {
            let figure = mission.rules.body(agents.kinds[id]).filter(|_| agents.there[id]);
            let Some(figure) = figure else {
                *shown = None;
                return;
            };
            let Frame { at, axes } = agents.frame(id);
            let place = Affine3A::from_mat3_translation(axes * mission.size(id), at);
            // Whoever is put elsewhere does not fly there.
            shown.take_if(|own| own.places[1].translation.distance(place.translation) >= 1.0);
            if let Some(own) = shown {
                own.places = [own.places[1], place];
                if steps - own.posed < own.takes {
                    return;
                }
            }
            let doing = &agents.doing[id];
            let look = Vec2::new(doing.twist, agents.bodies[id].look.y);
            // The fallen lie where they are, and there are many of them in the end.
            let turns = agents.extras(id).is_some_and(|own| !own.bones.is_empty());
            let [legs, arms] = &doing.channels;
            let still = legs.rests().zip(arms.rests()).filter(|_| !turns);
            let still = still.map(|(legs, arms)| ([legs, arms], look));
            if let Some(own) = shown.as_mut().filter(|own| still.is_some() && own.still == still) {
                return own.stay(steps);
            }
            let actions = &mission.rules.actions;
            figure.skeleton.pose(actions, &figure.clips, &doing.channels, look, pose);
            let mut bones = figure.skeleton.places(pose);
            mission.turn_bones(&figure.skeleton, id, &mut bones);
            let far = eye.map_or(0.0, |eye| eye.distance(at));
            let takes = 1 + ((far / POSE_LASTS.0) as u64).min(POSE_LASTS.1 - 1);
            match shown {
                Some(own) => {
                    own.pose(bones, steps, takes);
                    own.still = still;
                }
                // Not all who have come in the same step take their poses in the same ones.
                None => {
                    let posed = steps - (id as u64 % takes).min(steps);
                    let bones = Arc::new(bones);
                    let poses = [bones.clone(), bones];
                    *shown = Some(Shown { places: [place; 2], poses, posed, takes, still });
                }
            }
        });
    }

    pub(crate) fn end(&mut self, scene: &mut Scene) {
        self.furniture.clear(scene);
        self.shown.clear();
        self.way = None;
    }
}

/// The way of the strike that comes at somebody from nearest, or a thrust.
fn threat(mission: &Mission, id: AgentId) -> Way {
    let agents = &mission.agents;
    let at = agents.frame(id).at;
    let strikes = |other: &AgentId| {
        let doing = &agents.doing[*other];
        matches!(doing.attack, Attack::Readying | Attack::Releasing)
            && agents.is_alive(*other)
            && mission.relation(*other, id) < 0
    };
    let far = |other: &AgentId| agents.frame(*other).at.distance_squared(at);
    let nearest = agents.iter().filter(strikes).min_by(|a, b| far(a).total_cmp(&far(b)));
    let way = nearest.and_then(|other| agents.doing[other].strikes);
    way.map_or(Way::Thrust, |(way, _)| way)
}

/// Between two affine transforms that are close to each other.
fn between(from: &Affine3A, to: &Affine3A, part: f32) -> Affine3A {
    let mix = |a: glam::Vec3A, b: glam::Vec3A| a.lerp(b, part);
    let (a, b) = (&from.matrix3, &to.matrix3);
    Affine3A {
        matrix3: glam::Mat3A::from_cols(
            mix(a.x_axis, b.x_axis),
            mix(a.y_axis, b.y_axis),
            mix(a.z_axis, b.z_axis),
        ),
        translation: mix(from.translation, to.translation),
    }
}

impl World {
    /// Takes in what the file of the scene lists, whose shape is this one, and what stops people at each prop of
    /// the module.
    pub fn furnish(&mut self, shape: ShapeId, things: Vec<Standing>, bodies: Arc<Vec<Vec<Vec3>>>) {
        let furniture = &mut self.battle.furniture;
        furniture.clear(&mut self.scene);
        (furniture.shape, furniture.things) = (Some(shape), things);
        furniture.know(bodies);
    }

    pub fn mission(&self) -> Option<&Mission> {
        self.module.as_ref()?.machine.mission.as_deref()
    }

    /// The scene of the mission that scripts want to begin, by its name in `scenes.txt`, or what is wrong with
    /// it.
    pub fn mission_wanted(&self) -> Option<Result<String, Words>> {
        let module = self.module.as_ref().filter(|module| module.wants_mission)?;
        let number = module.machine.state.campaign.next.scene;
        let names = &module.machine.data().names.scenes;
        let name = usize::try_from(number).ok().and_then(|number| names.get(number)).cloned();
        Some(name.ok_or_else(|| {
            say!(
                "a script sends the player into scene {number}, which does not exist",
                "脚本让玩家进入 {number} 号场景，没有这个场景"
            )
        }))
    }

    /// What a mission needs to know about the scene that is there.
    pub(crate) fn stage(&self) -> Stage {
        let entry = |(number, (at, yaw)): (&u32, &(DVec3, f64))| {
            (i64::from(*number), Frame::upright(at.as_vec3(), *yaw as f32))
        };
        Stage {
            entries: self.entries.iter().map(entry).collect(),
            bounds: self.battle.bounds,
            paths: self.battle.paths.clone(),
            things: self.battle.furniture.things.clone(),
        }
    }

    /// How many bones [`Self::stand`] gives for somebody.
    pub fn bones_of(&self, soldier: &Soldier) -> usize {
        let kind = if soldier.is_horse { Kind::Horse } else { Kind::Human };
        let figure = self.mission().and_then(|mission| mission.rules.body(kind));
        figure.map_or(0, |figure| figure.skeleton.bones())
    }

    /// Everybody in the mission, with a number that is another one as soon as he looks different.
    pub fn outfits(&self) -> Vec<(AgentId, u64)> {
        let Some(mission) = self.mission() else { return vec![] };
        let agents = &mission.agents;
        let there: Vec<AgentId> = agents.iter().collect();
        openwarband_mission::each(&there, |agent| {
            let agent = *agent;
            let mut hasher = DefaultHasher::new();
            let origin = &agents.origins[agent];
            (origin.troop, origin.dna, agents.kinds[agent] == Kind::Horse).hash(&mut hasher);
            for (place, item) in agents.gear[agent].items.iter().enumerate() {
                item.map(|item| (place, item.kind)).hash(&mut hasher);
            }
            frames(mission, agent).for_each(|frame| frame.hash(&mut hasher));
            (agent, hasher.finish())
        })
    }

    /// What somebody in the mission looks like.
    pub fn soldier(&self, agent: AgentId) -> Option<Soldier> {
        let module = self.module.as_ref()?;
        let mission = module.machine.mission.as_ref()?;
        let (agents, kinds) = (&mission.agents, &mission.rules.items);
        let gear = agents.gear.get(agent)?;
        let is_horse = agents.kinds[agent] == Kind::Horse;
        let places = if is_horse { 8..9 } else { 0..WEAPON_SLOTS + 4 };
        let things = gear.items.iter().enumerate().filter(|(place, _)| places.contains(place));
        let items = things.filter_map(|(place, item)| Some((place, item.as_ref()?.of(kinds)?)));
        // Arrows are in no hand, and their quivers are not shown yet.
        let seen = items.filter(|(_, kind)| !kind.what.is_ammo() || kind.what.is_ranged());
        let origin = &agents.origins[agent];
        let troop = usize::try_from(origin.troop).ok();
        let troop = troop.and_then(|troop| module.machine.state.campaign.troops.get(troop));
        Some(Soldier {
            agent,
            // The first bits of its flags are the number of its skin.
            skin: troop.map_or(0, |troop| troop.flags & 15) as usize,
            face: module.machine.face_of(origin.troop, origin.dna).0,
            is_horse,
            items: seen.map(|(place, kind)| (place, kind.id.clone())).collect(),
            frames: frames(mission, agent).collect(),
        })
    }

    /// Everybody of the mission as he is seen.
    pub fn crowd(&self) -> Option<Crowd<'_>> {
        let player = self.mission()?.player.filter(|player| self.sees_through(*player));
        let Battle { shown, steps, .. } = &self.battle;
        Some(Crowd { mission: self.mission()?, shown, steps: *steps, eyes_of: player })
    }

    /// Where somebody of the mission is, `part` of the way from the step before to this one.
    pub fn stand(&self, agent: AgentId, part: f64) -> Option<Stand> {
        self.crowd()?.stand(agent, part).map(Stand::from)
    }

    /// Says where the last picture was seen from, so that whoever is far away is shown with less work.
    pub fn seen_from(&mut self, eye: Vec3) {
        self.battle.eye = Some(eye);
    }

    /// Whether somebody of the mission wears or holds what is at this place among his things.
    pub fn shows(&self, agent: AgentId, place: usize) -> bool {
        self.crowd().is_some_and(|crowd| crowd.shows(agent, place))
    }

    /// What can fly in the mission: all that anybody has to shoot or to throw, each of them once.
    pub fn missile_items(&self) -> Vec<String> {
        let Some(mission) = self.mission() else { return vec![] };
        let kinds = &mission.rules.items;
        let items = mission.agents.gear.iter().flat_map(|gear| gear.items.iter().flatten());
        let ammo = items.filter_map(|item| item.of(kinds)).filter(|kind| kind.what.is_ammo());
        let names: BTreeSet<String> = ammo.map(|kind| kind.id.clone()).collect();
        names.into_iter().collect()
    }

    /// What flies and lies around in the mission, `part` of the way from the step before to this one.
    pub fn missiles(&self, part: f64) -> impl Iterator<Item = Flying<'_>> {
        let mission = self.mission();
        let missiles = mission.into_iter().flat_map(|m| m.missiles.iter().map(move |own| (m, own)));
        missiles.filter_map(move |(mission, missile)| {
            let item = &missile.item.of(&mission.rules.items)?.id;
            let ahead = missile.flies.try_normalize()?;
            let right = ahead.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
            let axes = glam::Mat3::from_cols(right, ahead, right.cross(ahead));
            let back = if missile.lies { 0.0 } else { (1.0 - part as f32) * STEP };
            let place = Affine3A::from_mat3_translation(axes, missile.at - missile.flies * back);
            Some(Flying { item, place })
        })
    }

    /// The things of the mission that are not as in the file of its scene, `part` of the way from the step
    /// before to this one.
    pub fn things(&self, part: f64) -> impl Iterator<Item = Moved<'_>> {
        let mission = self.mission();
        let things = mission.into_iter().flat_map(|m| m.things.iter().map(move |own| (m, own)));
        things.filter(|(_, (_, own))| own.is_apart() || own.level > 0).map(
            move |(mission, (id, thing))| {
                let back = (1.0 - part) * f64::from(STEP * mission.time_speed);
                let Frame { at, axes } = thing.frame_at(mission.time - back);
                let axes = axes * Mat3::from_diagonal(thing.scale);
                let seen = thing.there && thing.visible && thing.opacity > 0.0;
                let look = if seen { mission.look(thing) } else { None };
                let frame =
                    thing.deform.map(|deform| deform.at(mission.time - back).0.round() as i32);
                let place = Affine3A::from_mat3_translation(axes, at);
                Moved { thing: id, look, frame, paints: &thing.paints, place, level: thing.level }
            },
        )
    }

    /// What things of the mission may look like: all that are there, and those that scripts name to put up.
    pub fn things_looks(&self) -> BTreeSet<Look<'_>> {
        let Some(module) = &self.module else { return BTreeSet::new() };
        let Some(mission) = &module.machine.mission else { return BTreeSet::new() };
        let machine = &module.machine;
        let props = [
            ("spawn_scene_prop", 0),
            ("replace_scene_props", 1),
            ("replace_scene_items_with_scene_props", 1),
            ("replace_prop_instance", 1),
        ];
        let props = props.iter().flat_map(|(name, at)| machine.given(name, *at));
        let props = props.filter_map(|kind| mission.rules.props.get(usize::try_from(kind).ok()?));
        let items = machine.given("spawn_item", 0).into_iter();
        let items = items.filter_map(|kind| mission.rules.items.get(usize::try_from(kind).ok()?));
        let there = mission.things.iter().filter_map(|(_, thing)| mission.look(thing));
        let named = props.map(|kind| Look::Prop(&kind.id));
        there.chain(named).chain(items.map(|kind| Look::Item(&kind.id))).collect()
    }
}

/// The frames that the meshes of somebody have now, where scripts have changed them.
fn frames(mission: &Mission, agent: AgentId) -> impl Iterator<Item = (u8, i32)> {
    let extras = mission.agents.extras(agent);
    let meshes = extras.into_iter().flat_map(|own| &own.meshes);
    meshes.filter_map(|(number, mesh)| {
        Some((*number, mesh.deform?.at(mission.time).0.round() as i32))
    })
}

/// More props stand around than anybody can be stopped by.
pub(crate) fn too_many() -> Words {
    say!(
        "props that scripts have put up or moved have more than {MOST_TRIANGLES} triangles together; people walk through the rest",
        "脚本放的和动过的物件，三角形加起来超过 {MOST_TRIANGLES} 个；多出来的不挡人"
    )
}

/// What the player does with keys that he has just pressed: he answers a question, leaves, or talks to somebody.
pub(crate) fn act(machine: &mut Machine, ground: &dyn openwarband_mission::Ground) {
    let [yes, no] = [YES, NO].map(|key| machine.keys.clicked.contains(&key));
    let [uses, leaves] = [does::USE, does::LEAVE].map(|own| machine.keys.clicks(own));
    if machine.question().is_some() {
        if yes || no {
            machine.answer_question(yes);
        }
        return;
    }
    if machine.state.campaign.shown.talk.is_some() {
        return;
    }
    if leaves {
        machine.leave_mission();
    }
    let [inventory, orders] = [does::INVENTORY, does::ORDERS].map(|own| machine.keys.clicks(own));
    let keys = [(inventory, Pressed::Inventory), (no, Pressed::Escape), (orders, Pressed::Battle)];
    keys.into_iter().filter(|(is, _)| *is).for_each(|(_, key)| machine.tell_key(key));
    let Some(mission) = machine.mission.as_mut().filter(|_| uses) else { return };
    let alive = mission.player.filter(|own| mission.agents.is_alive(*own));
    let Some(player) = alive else { return };
    // Whoever rides gets off. On foot, a door that he looks at comes first, then somebody to talk to, then a
    // horse, and then what lies there.
    if mission.agents.riding[player].horse.is_some() {
        mission.agents.controls[player].carries = Some(Carry::Mount);
        return;
    }
    if mission.usable_for(ground, player).is_some() {
        return;
    }
    let talks = mission.person_ahead(player).is_some_and(|agent| machine.talk_to(agent));
    if !talks && let Some(mission) = &mut machine.mission {
        let horse = mission.horse_ahead(ground, player);
        let carry = horse.map_or(Carry::PickUp, |_| Carry::Mount);
        mission.agents.controls[player].carries = Some(carry);
    }
}

/// Why no mission can begin.
pub(crate) fn no_rules() -> Words {
    say!(
        "the mission cannot begin, because the files of the game are not open",
        "任务开不了：没有打开游戏的文件"
    )
}

/// The scene that plugins and players share, for operations of scripts that ask it. While somebody changes it,
/// nothing is there.
pub(crate) struct Around(pub Rc<RefCell<Shared>>);

impl openwarband_mission::Ground for Around {
    fn walk(&self, walk: &Walk) -> Footing {
        let stays = || Footing::level(walk.foot);
        self.0.try_borrow().map_or_else(|_| stays(), |own| Walkable(&own.world.scene).walk(walk))
    }

    fn walk_all(&self, walks: &[Walk]) -> Vec<Footing> {
        match self.0.try_borrow() {
            Ok(own) => Walkable(&own.world.scene).walk_all(walks),
            Err(_) => walks.iter().map(|walk| Footing::level(walk.foot)).collect(),
        }
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        Walkable(&self.0.try_borrow().ok()?.world.scene).touches(from, to)
    }

    fn looked(&self) -> u64 {
        self.0.try_borrow().map_or(0, |own| own.world.scene.looked())
    }

    fn meets(
        &self,
        mission: &Mission,
        one: ThingId,
        other: Option<ThingId>,
        most: u64,
    ) -> (bool, u64) {
        self.0.try_borrow().map_or((false, 0), |own| {
            own.world.battle.furniture.meets(&own.world.scene, mission, one, other, most)
        })
    }

    fn terrain(&self, at: Vec2) -> Option<f32> {
        Walkable(&self.0.try_borrow().ok()?.world.scene).terrain(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openwarband_mission::{Actions, Ground, PropKind, Sort};

    /// A wall that stands across the way at Y 5, and the ground.
    fn scene() -> (Scene, Mission, Furniture) {
        let square = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| vec![a, b, c, a, c, d];
        let flat = |x: f32, y: f32| Vec3::new(x, y, 0.0);
        let ground =
            square(flat(-20.0, -20.0), flat(20.0, -20.0), flat(20.0, 20.0), flat(-20.0, 20.0));
        let high = |x: f32, z: f32| Vec3::new(x, 0.0, z);
        let wall = square(high(-3.0, 0.0), high(3.0, 0.0), high(3.0, 3.0), high(-3.0, 3.0));
        let mut scene = Scene::default();
        let stone = scene.material_id("stone");
        let all: Vec<Vec3> =
            ground.into_iter().chain(wall.iter().map(|corner| *corner + Vec3::Y * 5.0)).collect();
        let parts = [GROUND_PART, GROUND_PART, part(0), part(0)];
        let shape = scene.add_parted_shape(&all, &[stone; 4], &parts);
        let actions = openwarband_module::read("actions.txt", "0\n".into()).unwrap();
        let kind = PropKind { id: "spr_wall".into(), ..PropKind::default() };
        let mut rules = Rulebook::new(Actions::new(&actions).unwrap(), vec![]);
        rules.props = vec![kind];
        let mut mission = Mission::new(Arc::new(rules), 0, 0);
        mission.put_thing(Sort::Prop, 0, Frame::upright(Vec3::Y * 5.0, 0.0)).unwrap();
        let bodies = Arc::new(vec![wall]);
        let mut furniture = Furniture { shape: Some(shape), ..Furniture::default() };
        furniture.know(bodies);
        (scene, mission, furniture)
    }

    #[test]
    fn whoever_is_far_away_goes_evenly_from_pose_to_pose() {
        let bones = |step: u64| vec![Affine3A::from_translation(Vec3::X * step as f32)];
        let places = [Affine3A::IDENTITY; 2];
        let poses = [6, 10].map(|step| Arc::new(bones(step)));
        let mut own = Shown { places, poses, posed: 10, takes: 4, still: None };
        let mut was = 6.0;
        for step in 10..30 {
            if step - own.posed == 4 {
                own.pose(bones(step), step, 4);
            }
            for part in [0.25, 0.5, 0.75, 1.0] {
                let now = Stand::from(own.stand(step, part)).bones[0].translation.x;
                assert!((now - was - 0.25).abs() < 1e-4, "{was} {now}");
                was = now;
            }
        }
    }

    #[test]
    fn two_props_meet_if_the_surface_of_one_cuts_the_other() {
        let (mut scene, mut mission, mut furniture) = scene();
        // Another wall that stands across the first one, and one far away.
        let across = Frame::upright(Vec3::new(0.0, 5.0, 0.5), std::f32::consts::FRAC_PI_2);
        let other = mission.spawn(Sort::SpawnedProp, 0, across).unwrap();
        let far = mission.spawn(Sort::SpawnedProp, 0, Frame::upright(Vec3::Y * 15.0, 0.0)).unwrap();
        furniture.settle(&mut scene, &mission);
        let meets = |one, two| furniture.meets(&scene, &mission, one, two, u64::MAX).0;
        assert!(meets(0, Some(other)) && meets(other, Some(0)) && meets(0, None));
        assert!(!meets(0, Some(far)) && !meets(far, None) && !meets(0, Some(0)));
        // It stops when there is nothing left of what it may look at, however much stands there.
        for n in 0..1000 {
            let at = Frame::upright(Vec3::Y * (15.0 + n as f32 * 0.01), 0.0);
            mission.spawn(Sort::SpawnedProp, 0, at).unwrap();
        }
        furniture.settle(&mut scene, &mission);
        let (_, all) = furniture.meets(&scene, &mission, far, None, u64::MAX);
        let (_, looked) = furniture.meets(&scene, &mission, far, None, 3000);
        assert!(all > 5_000 && (1000..4000).contains(&looked), "{looked} of {all}");
    }

    #[test]
    fn whoever_walks_is_stopped_where_a_prop_is_now() {
        let (mut scene, mut mission, mut furniture) = scene();
        let mut meets = |mission: &Mission, scene: &mut Scene| {
            furniture.settle(scene, mission);
            let touch = Walkable(scene).touches(Vec3::Z, Vec3::new(0.0, 15.0, 1.0));
            touch.map(|touch| (touch.at.y, touch.thing))
        };
        assert_eq!(meets(&mission, &mut scene), Some((5.0, Some(0))));
        mission.place_thing(0, Frame::upright(Vec3::Y * 9.0, 0.0));
        assert_eq!(meets(&mission, &mut scene), Some((9.0, Some(0))));
        // One that does not stop anybody, and another one that a script has put up.
        mission.things.change(0, |wall| wall.solid = false);
        assert_eq!(meets(&mission, &mut scene), None);
        let at = Frame::upright(Vec3::Y * 2.0, 0.0);
        let other = mission.spawn(Sort::SpawnedProp, 0, at).unwrap();
        assert_eq!(meets(&mission, &mut scene), Some((2.0, Some(other))));
        assert_eq!(Walkable(&scene).terrain(Vec2::new(0.0, 2.0)), Some(0.0));
        // A thousand more have the same triangles.
        for n in 0..1000 {
            let at = Frame::upright(Vec3::new(0.0, 100.0 + n as f32, 0.0), 0.0);
            mission.spawn(Sort::SpawnedProp, 0, at).unwrap();
        }
        assert_eq!(meets(&mission, &mut scene), Some((2.0, Some(other))));
        assert_eq!((furniture.ready.len(), furniture.triangles), (1, 2002));
        // There may not be endlessly many triangles, however often they are the same.
        furniture.triangles = MOST_TRIANGLES - 2;
        for y in [3.0, 4.0] {
            let at = Frame::upright(Vec3::new(0.0, y, 0.0), 0.0);
            mission.spawn(Sort::SpawnedProp, 0, at).unwrap();
        }
        furniture.settle(&mut scene, &mission);
        assert!(furniture.too_many && furniture.triangles == MOST_TRIANGLES);
        furniture.triangles = furniture.changed.values().filter_map(|own| own.1).count() * 2;
        // The next mission finds the scene as it is in its file, and nothing of this one is left.
        furniture.clear(&mut scene);
        assert_eq!((scene.shapes().count(), furniture.triangles), (1, 0));
        let touch = Walkable(&scene).touches(Vec3::Z, Vec3::new(0.0, 15.0, 1.0)).unwrap();
        assert_eq!((touch.at.y, touch.thing), (5.0, Some(0)));
    }
}
