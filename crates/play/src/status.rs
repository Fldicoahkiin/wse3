//! What lies over the picture of a scene: how the player is, what is in his hands, and who is before him.

use crate::Module;
use glam::{Quat, Vec3};
use openwarband_mission::{
    AgentId, Ground, Item, ItemKind, ItemType, Mission, PropKind, WEAPON_SLOTS,
};
use openwarband_screens::{Data, Datum};
use openwarband_script::{Machine, Role};
use openwarband_table::{Origin, Parameter};
use openwarband_words::say;

/// The parameter for how many messages are on the screen at once.
pub(crate) const MESSAGES: &str = "text.messages";

pub(crate) static PARAMETERS: [Parameter; 2] = [
    Parameter::number("agent.opens", 5.0, [0.0, 100.0], Origin::Program, || {
        say!(
            "Metres from the eyes of the player to a chest that he can open.",
            "箱子离玩家的眼睛多少米以内能打开。"
        )
    }),
    Parameter::whole(
        MESSAGES,
        100.0,
        [1.0, 200.0],
        Origin::File("module.ini", "maximum_number_of_notification_messages"),
        || {
            say!(
                "How many messages are on the left of the screen at once. With more of them, the oldest ones are gone at once.",
                "屏幕左侧同时显示多少条消息。超出时，最早的几条立刻消失。"
            )
        },
    ),
];

/// What is before the player, by `tooltip_` in the additions of WSE2 to `header_common.py`.
const HINT_PERSON: i64 = 1;
const HINT_PROP: i64 = 9;
const HINT_BREAKABLE: i64 = 10;

/// `sokf_type_container` in `header_scene_props.py`, and the part of the flags that says what a prop is.
const CONTAINER: u64 = 5;
const TYPE: u64 = 0xff;

/// Metres from the feet of somebody of the usual size to his eyes, what a horse of the usual size adds to that, and how
/// far before them he begins to look for a chest.
const EYES: f32 = 1.5;
const ON_HORSE: f32 = 0.9;
const BEFORE_EYES: f32 = 0.05;

/// The pictures of a shield have so many steps.
const STEPS: f32 = 5.0;

/// The key to use things with, by `gk_` in `header_triggers.py`.
const USE: i64 = 4;

/// The ammunition that a weapon takes. What is thrown is its own.
fn ammunition(what: ItemType) -> Option<ItemType> {
    match what {
        ItemType::Bow => Some(ItemType::Arrows),
        ItemType::Crossbow => Some(ItemType::Bolts),
        ItemType::Pistol | ItemType::Musket => Some(ItemType::Bullets),
        ItemType::Thrown => Some(ItemType::Thrown),
        _ => None,
    }
}

fn share(mission: &Mission, agent: AgentId) -> f64 {
    let life = &mission.agents.lives[agent];
    f64::from((life.health / life.most.max(1.0)).clamp(0.0, 1.0))
}

/// What the page of a scene is given. Nothing if there is nobody whom the player steers.
pub(crate) fn data(mission: &Mission, ahead: &Ahead, has_crosshair: bool) -> Option<Data> {
    let player = mission.player.filter(|own| mission.agents.is_alive(*own))?;
    let kinds = &mission.rules.items;
    let gear = &mission.agents.gear[player];
    let kind = |item: &Item| -> Option<&ItemKind> { item.of(kinds) };
    let held = gear.held.map(|place| gear.items.get(usize::from(place?))?.as_ref());
    let [right, left] = held;
    let takes = right.and_then(kind).and_then(|kind| ammunition(kind.what));
    let is_taken = |item: &&Item| kind(item).map(|kind| kind.what) == takes;
    let weapons = gear.items[..WEAPON_SLOTS].iter().flatten();
    let ammo: i32 = match takes {
        // Of things to throw, those in the hand count.
        Some(ItemType::Thrown) => right.map_or(0, |item| item.ammo),
        Some(_) => weapons.filter(is_taken).map(|item| item.ammo.max(0)).sum(),
        None => 0,
    };
    let shield = left.and_then(|item| Some((item, kind(item)?)));
    let shield = shield.filter(|(_, kind)| kind.what == ItemType::Shield);
    let shield = shield.map(|(item, kind)| {
        let share = item.hit_points as f32 / (kind.hit_points as f32).max(1.0);
        (share.clamp(0.0, 1.0) * STEPS).ceil().max(1.0) * 100.0 / STEPS
    });
    let horse = mission.agents.riding[player].horse;
    let flag = |on: bool| Datum::Number(on.into());
    let all = [
        ("health", Datum::Number(share(mission, player))),
        ("rides", flag(horse.is_some())),
        ("horse_health", Datum::Number(horse.map_or(0.0, |horse| share(mission, horse)))),
        ("shoots", flag(takes.is_some())),
        ("ammo", Datum::Number(ammo.into())),
        ("is_loaded", flag(right.is_some_and(|item| !item.is_empty) && ammo > 0)),
        ("has_shield", flag(shield.is_some())),
        ("shield", Datum::Number(shield.unwrap_or(0.0).into())),
        ("crosshair", flag(has_crosshair)),
        ("name", Datum::Text(ahead.name.clone())),
        ("hint", Datum::Text(ahead.hint.clone())),
    ];
    Some(all.map(|(name, datum)| (name.to_owned(), datum)).into())
}

/// What is before the player, and what stands on the plate about it.
#[derive(Debug, Default)]
pub(crate) struct Ahead {
    /// The number of a prop that he can use, and somebody he can talk to.
    what: (Option<i64>, Option<AgentId>),
    /// The chest before him, by the number that its place in the scene has.
    chest: Option<i64>,
    name: String,
    /// What he can do with it.
    hint: String,
}

/// The chest that somebody looks at from so many metres at most.
fn chest_before(mission: &Mission, ground: &dyn Ground, own: AgentId, reach: f32) -> Option<i64> {
    let body = &mission.agents.bodies[own];
    let ahead = Quat::from_rotation_z(body.look.x) * Quat::from_rotation_x(body.look.y) * Vec3::Y;
    let horse = mission.agents.riding[own].horse;
    let horse = horse.map_or(0.0, |horse| ON_HORSE * mission.agents.bodies[horse].scale);
    let eye = mission.agents.frame(own).at + Vec3::Z * (EYES * body.scale + horse);
    let from = eye + ahead * BEFORE_EYES;
    let seen = ground.touches(from, from + ahead * reach)?.thing?;
    let thing = mission.things.get(seen).filter(|thing| thing.there)?;
    let kind = mission.rules.props.get(usize::try_from(thing.kind).ok()?)?;
    let is_chest = thing.sort.is_prop() && kind.flags & TYPE == CONTAINER;
    is_chest.then(|| thing.variations[0].into())
}

/// Opens the chest before the player if he uses it now.
pub(crate) fn open_chest(module: &mut Module) {
    let machine = &mut module.machine;
    let is_free = machine.dealing().is_none() && machine.state.campaign.shown.talk.is_none();
    let is_alone = machine.online.role == Role::Alone;
    if let Some(chest) = module.ahead.chest
        && is_free
        && is_alone
        && machine.keys.clicks(USE)
        && let Err(why) = machine.open_chest(chest)
    {
        module.said.push(why.to_string());
    }
}

/// Looks at what is before the player now. He can open chests from so many metres.
pub(crate) fn look_ahead(module: &mut Module, ground: &dyn Ground, opens: f32) {
    let mission = module.machine.mission.as_ref();
    let player = mission.and_then(|mission| Some((mission, mission.player?)));
    let player = player.filter(|(mission, own)| mission.agents.is_alive(*own));
    let what = player.map_or((None, None), |(mission, own)| {
        let hides = |kind: i64| module.hidden_hints.contains(&kind);
        let prop = mission.usable_for(ground, own).and_then(|thing| mission.things.get(thing));
        let prop = prop.filter(|prop| {
            let kind = usize::try_from(prop.kind).ok().and_then(|at| mission.rules.props.get(at));
            let breaks = kind.is_some_and(PropKind::is_destructible);
            !hides(if breaks { HINT_BREAKABLE } else { HINT_PROP })
        });
        let person = mission.person_ahead(own);
        let person = person.filter(|other| mission.relation(own, *other) >= 0);
        let person = person.filter(|_| !hides(HINT_PERSON));
        (prop.map(|prop| prop.kind), person)
    });
    let chest = player.and_then(|(mission, own)| chest_before(mission, ground, own, opens));
    // The words come from a script, which does not have to run each time.
    if module.ahead.what != what || module.ahead.chest != chest {
        let (name, hint) = match (chest, what) {
            (Some(chest), (None, None)) if !module.hidden_hints.contains(&HINT_PROP) => {
                // One that belongs to nobody holds the things of the player.
                let (name, hint) = match module.machine.chest_of(chest) {
                    Some(_) => (("ui_chest", "Chest"), ("ui_open", "Open")),
                    None => {
                        (("ui_baggage", "Baggage"), ("ui_access_inventory", "Access inventory"))
                    }
                };
                (module.word(name.0, name.1), module.word(hint.0, hint.1))
            }
            _ => (name(&mut module.machine, what.0, what.1), String::new()),
        };
        module.ahead = Ahead { what, chest, name, hint };
    }
}

/// How something can be used, or the name of somebody.
fn name(machine: &mut Machine, prop: Option<i64>, person: Option<AgentId>) -> String {
    if let Some(text) = prop.and_then(|prop| machine.use_text(prop)).filter(|text| !text.is_empty())
    {
        return text;
    }
    let origins = machine.mission.as_ref().map(|mission| &mission.agents.origins);
    let troop = person.and_then(|agent| Some(origins?.get(agent)?.troop));
    let troop = troop.and_then(|troop| usize::try_from(troop).ok());
    let troop = troop.and_then(|at| machine.state.campaign.troops.get(at));
    troop.map(|troop| troop.name.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;
    use openwarband_mission::{
        Able, Actions, Arrival, Footing, Frame, Gear, Kind, Level, Origin, Rulebook, Side, Sort,
        Standing, Touch, Walk,
    };
    use std::sync::Arc;

    /// A wall across the way, so many metres ahead and up to a height, which belongs to the first thing.
    struct Wall(f32, f32);

    impl Ground for Wall {
        fn walk(&self, walk: &Walk) -> Footing {
            Level.walk(walk)
        }

        fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
            let share = (self.0 - from.y) / (to.y - from.y);
            let at = from.lerp(to, share);
            let meets = (0.0..=1.0).contains(&share) && at.z < self.1;
            meets.then_some(Touch { at, normal: Vec3::NEG_Y, thing: Some(0) })
        }

        fn terrain(&self, at: Vec2) -> Option<f32> {
            Level.terrain(at)
        }
    }

    /// Somebody of a size who looks ahead, and a prop of this type whose place in the scene has the number 3.
    fn mission(flags: u64, scale: f32) -> Mission {
        let actions = openwarband_module::read("actions.txt", "0\n".into()).unwrap();
        let mut rules = Rulebook::new(Actions::new(&actions).unwrap(), vec![]);
        rules.props = vec![PropKind { id: "spr_it".into(), flags, ..PropKind::default() }];
        let mut mission = Mission::new(Arc::new(rules), 0, 0);
        mission.furnish(&[Standing {
            sort: Sort::Prop,
            name: "spr_it".into(),
            at: Frame::default(),
            scale: Vec3::ONE,
            variations: [3, 0],
        }]);
        let who = |kind: Kind, scale: f32| Arrival {
            kind,
            origin: Origin { troop: 0, party: -1, entry: 0, dna: 0 },
            able: Able::default(),
            at: Frame::default(),
            health: 50.0,
            side: Side::default(),
            gear: Gear::default(),
            scale,
        };
        mission.arrive(who(Kind::Human, scale)).unwrap();
        mission.arrive(who(Kind::Horse, 1.2)).unwrap();
        mission
    }

    #[test]
    fn a_chest_is_open_to_whoever_looks_at_it_from_five_metres() {
        let chest = mission(CONTAINER, 1.0);
        let sees = |mission: &Mission, far: f32| chest_before(mission, &Wall(far, 9.0), 0, 5.0);
        assert_eq!([2.7, 5.04, 5.06].map(|far| sees(&chest, far)), [Some(3), Some(3), None]);
        // `sokf_type_barrier` is none.
        assert_eq!(sees(&mission(9, 1.0), 2.7), None);
    }

    #[test]
    fn whoever_is_taller_or_rides_looks_over_a_low_chest() {
        // His eyes are 1.5 times as high as he is large, and a horse adds 0.9 times its own size.
        let sees = |scale: f32, rides: bool, high: f32| {
            let mut mission = mission(CONTAINER, scale);
            mission.agents.mount(0, rides.then_some(1));
            chest_before(&mission, &Wall(2.0, high), 0, 5.0).is_some()
        };
        assert_eq!([1.49, 1.51].map(|high| sees(1.0, false, high)), [false, true]);
        assert_eq!([1.79, 1.81].map(|high| sees(1.2, false, high)), [false, true]);
        assert_eq!([2.57, 2.59].map(|high| sees(1.0, true, high)), [false, true]);
    }
}
