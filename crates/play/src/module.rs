//! The module that a game is played with: its scripts, and what belongs to a campaign.

use crate::{
    Error, Event, House, Online, Others, Result, SavedGame, World,
    input::{Change, Hand},
    map,
    others::Away,
    status::{self, Ahead, MESSAGES},
    windows::{self, Touch, Windows},
    wishes::{self, Errand, Wishes},
};
use openwarband_net::{Key, Visitor};
use openwarband_screens::{Act, Data, Datum, Handle, Happened, Press, Reading, Shelf, draw};
use openwarband_script::{
    CAMP, Event as Told, Handed, Machine, Making, Newcomer, Role, Rules, Setting, State,
    Translation, other_spelling,
};
use openwarband_table::{By, Origin};
use openwarband_words::{Words, say};
use std::{
    collections::{BTreeSet, VecDeque},
    net::SocketAddr,
    path::{Path, PathBuf},
    rc::Rc,
    time::Instant,
};

/// The numbers that scripts have for keys, by our names for them. They are those of `header_triggers.py`.
#[rustfmt::skip]
const KEYS: &[(&str, i64)] = &[
    ("escape", 0x01), ("1", 0x02), ("2", 0x03), ("3", 0x04), ("4", 0x05), ("5", 0x06), ("6", 0x07),
    ("7", 0x08), ("8", 0x09), ("9", 0x0a), ("0", 0x0b), ("minus", 0x0c), ("equals", 0x0d),
    ("backspace", 0x0e), ("tab", 0x0f), ("q", 0x10), ("w", 0x11), ("e", 0x12), ("r", 0x13),
    ("t", 0x14), ("y", 0x15), ("u", 0x16), ("i", 0x17), ("o", 0x18), ("p", 0x19),
    ("left_bracket", 0x1a), ("right_bracket", 0x1b), ("enter", 0x1c), ("left_ctrl", 0x1d),
    ("a", 0x1e), ("s", 0x1f), ("d", 0x20), ("f", 0x21), ("g", 0x22), ("h", 0x23), ("j", 0x24),
    ("k", 0x25), ("l", 0x26), ("semicolon", 0x27), ("quote", 0x28), ("backquote", 0x29),
    ("left_shift", 0x2a), ("backslash", 0x2b), ("z", 0x2c), ("x", 0x2d), ("c", 0x2e), ("v", 0x2f),
    ("b", 0x30), ("n", 0x31), ("m", 0x32), ("comma", 0x33), ("period", 0x34), ("slash", 0x35),
    ("right_shift", 0x36), ("num_multiply", 0x37), ("left_alt", 0x38), ("space", 0x39),
    ("caps_lock", 0x3a), ("f1", 0x3b), ("f2", 0x3c), ("f3", 0x3d), ("f4", 0x3e), ("f5", 0x3f),
    ("f6", 0x40), ("f7", 0x41), ("f8", 0x42), ("f9", 0x43), ("f10", 0x44), ("num_7", 0x47),
    ("num_8", 0x48), ("num_9", 0x49), ("num_subtract", 0x4a), ("num_4", 0x4b), ("num_5", 0x4c),
    ("num_6", 0x4d), ("num_add", 0x4e), ("num_1", 0x4f), ("num_2", 0x50), ("num_3", 0x51),
    ("num_0", 0x52), ("num_decimal", 0x53), ("f11", 0x57), ("f12", 0x58), ("num_enter", 0x9c),
    ("right_ctrl", 0x9d), ("num_divide", 0xb5), ("right_alt", 0xb8), ("home", 0xc7), ("up", 0xc8),
    ("page_up", 0xc9), ("left", 0xcb), ("right", 0xcd), ("end", 0xcf), ("down", 0xd0),
    ("page_down", 0xd1), ("insert", 0xd2), ("delete", 0xd3), ("mouse_left", 0xe0),
    ("mouse_right", 0xe1), ("mouse_middle", 0xe2), ("mouse_4", 0xe3), ("mouse_5", 0xe4),
    ("pad_a", 0xf0), ("pad_b", 0xf1), ("pad_x", 0xf2), ("pad_y", 0xf3), ("pad_up", 0xf4),
    ("pad_down", 0xf5), ("pad_right", 0xf6), ("pad_left", 0xf7), ("pad_start", 0xf8),
    ("pad_back", 0xf9), ("pad_right_shoulder", 0xfa), ("pad_left_shoulder", 0xfb),
    ("pad_left_trigger", 0xfc), ("pad_right_trigger", 0xfd), ("pad_right_thumb", 0xfe),
    ("pad_left_thumb", 0xff),
];

/// The wheel of the mouse is two keys for scripts, one for each way.
const WHEEL_UP: i64 = 0xee;
const WHEEL_DOWN: i64 = 0xef;

/// The module of a world.
#[derive(Debug)]
pub struct Module {
    /// The name of its folder, and where that is.
    pub name: String,
    pub folder: PathBuf,
    pub machine: Box<Machine>,
    begun: bool,
    /// Whether somebody loads the scenes that scripts send the player into, see [`World::mission_wanted`].
    pub shows_scenes: bool,
    /// Scripts have asked for the mission that they have named.
    pub(crate) wants_mission: bool,
    /// How far the mouse has moved in this step, to the right and down.
    pub(crate) mouse: [f64; 2],
    /// What the screens are made of. Without it nothing on them can be touched.
    pub shelf: Option<Rc<dyn Shelf>>,
    /// What the player has done to them in this step.
    acts: Vec<(Act, Hand)>,
    /// Who has brought the pointer to where it is, and who holds its button since when.
    pointer: Hand,
    held: Touch,
    /// Who has pressed Enter in this step.
    pub(crate) entered: Option<Hand>,
    /// Width and height of the window. Some screens keep their proportions in it.
    window: [f32; 2],
    /// It begins with the main menu, which comes back whenever nothing else goes on. Otherwise a new campaign
    /// begins at once.
    pub first_menu: bool,
    /// Which plugins there are. The main menu says so.
    pub(crate) plugins: String,
    /// What the player should know before he plays. The main menu says so as well.
    pub notice: String,
    /// What lies behind the main menu and behind the screen that is seen while a place is loaded.
    pub backgrounds: [Datum; 2],
    /// The campaign as it was before a custom battle.
    before: Option<Box<State>>,
    /// The player wants to leave the game.
    pub quits: bool,
    /// The folder with the saved games of this module. Without one nothing is saved.
    pub saves: Option<PathBuf>,
    pub(crate) front: Front,
    /// Those that the player can choose from.
    saved: Vec<SavedGame>,
    /// Why the one that he has chosen last could not be loaded or deleted.
    pub(crate) trouble: String,
    /// The player has to decide whether that matters.
    pub(crate) asks: bool,
    /// Whoever runs the game can open the module again as a saved game needs it.
    pub reopens: bool,
    /// The saved game that is wanted, with a module that is opened anew.
    pub reopen: Option<String>,
    /// What the engine itself has to say to the player.
    pub(crate) said: Vec<String>,
    /// What the screen of the options is given.
    pub(crate) given: Data,
    /// Options that the player has set in this step.
    pub(crate) chosen: Vec<(String, f64)>,
    /// The party that scripts let the view of the map follow from now on.
    followed: Option<(i64, bool)>,
    /// The present day in the words of the module, and the hour for which it has been asked.
    date: (i64, String),
    pub(crate) windows: Windows,
    /// The options are seen behind the main menu.
    front_options: bool,
    /// The saved game that is played, to save over it.
    pub(crate) slot: Option<String>,
    /// The campaign before it has begun, for the next one.
    fresh: Option<Box<State>>,
    /// What has been said to the player, for the page with recent messages.
    pub(crate) recent: VecDeque<Said>,
    /// How many of them are on the screen at once, by [`MESSAGES`].
    lines: usize,
    /// Seconds that have passed, on the map and elsewhere.
    pub(crate) clock: f64,
    /// What is before the player in a scene.
    pub(crate) ahead: Ahead,
    /// Scripts have taken away what lies over a scene.
    hides_status: bool,
    /// A script does not want the cross in the middle of the picture to be seen, and does not want words about these
    /// kinds of things before the player, by `tooltip_`.
    hides_crosshair: bool,
    pub(crate) hidden_hints: BTreeSet<i64>,
    /// What scripts want of the computer of the player.
    pub(crate) wishes: Wishes,
    /// Radians by which the view of the map is turned to the left of north, and by which it looks down.
    pub(crate) looks: [f64; 2],
    /// Other people who play along.
    pub others: Option<Others>,
    /// The way to servers, if the player may go to any.
    pub online: Option<Box<Online>>,
}

/// Things that the player can do, by `gk_` in `header_triggers.py`, with their names in the language files.
#[rustfmt::skip]
const GAME_KEYS: &[(i64, &str, &str)] = &[
    (0, "ui_move_forward", "Move Forward"), (1, "ui_move_backward", "Move Backward"),
    (2, "ui_move_left", "Move Left"), (3, "ui_move_right", "Move Right"),
    (4, "ui_action", "Action"), (5, "ui_jump", "Jump"), (6, "ui_attack", "Attack"),
    (7, "ui_defend", "Defend"), (8, "ui_kick", "Kick"),
    (9, "ui_use_ranged_weapon_as_melee", "Toggle Weapon Mode"),
    (10, "ui_equip_weapon_1", "Equip Item 1"), (11, "ui_equip_weapon_2", "Equip Item 2"),
    (12, "ui_equip_weapon_3", "Equip Item 3"), (13, "ui_equip_weapon_4", "Equip Item 4"),
    (14, "ui_equip_next_weapon", "Equip Next Weapon"),
    (15, "ui_equip_next_shield", "Equip Next Shield"), (16, "ui_drop_weapon", "Drop Weapon"),
    (17, "ui_sheath_weapon", "Sheath Weapon"),
    (18, "ui_leave_location_retreat", "Leave Location/Retreat"), (19, "ui_zoom", "Zoom"),
    (20, "ui_view_outfit", "View Outfit"),
    (21, "ui_toggle_first_person_view", "Toggle First Person View"),
    (22, "ui_view_orders", "View Orders"), (43, "ui_character_window", "Character Window"),
    (44, "ui_inventory_window", "Inventory Window"), (45, "ui_party_window", "Party Window"),
    (46, "ui_quests_window", "Quests Window"), (47, "ui_game_log_window", "Game Log Window"),
    (48, "ui_quick_save", "Quick Save"),
];

/// What screens can have the engine do. Buttons for something else are off until somebody takes it.
const PRESSES: [&str; 12] = [
    "new_game",
    "load_game",
    "custom_battle",
    "options",
    "credits",
    "quit",
    "choose_save",
    "restore",
    "restore_all_the_same",
    "delete_save",
    "back",
    "done",
];

/// What is seen while nothing else goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Front {
    #[default]
    Menu,
    Saves,
    Options,
    Servers,
}
/// Something that was said to the player.
#[derive(Clone, Debug)]
pub(crate) struct Said {
    pub text: String,
    /// Red, green and blue.
    pub color: Option<u32>,
    /// On the clock of the module.
    pub at: f64,
}

/// Seconds that a line is on the screen at most.
const SEEN_FOR: f64 = 60.0;

/// Messages that are kept for the player to read again.
const MOST_RECENT: usize = 200;

/// The menu behind the button for reports on the bar of the map.
const REPORTS: &str = "menu_reports";

/// The numbers of two presentations that the original opens by itself: `game_credits` and
/// `game_custom_battle_designer`.
const CREDITS: i64 = 0;
const CUSTOM_BATTLE: i64 = 2;

/// Buttons of the engine that an agent may press. All others stay with the player, such as those for saved games, servers and
/// the end of the game.
const FOR_AGENTS: [&str; 54] = [
    "choose",
    "answer",
    "go_on",
    "new_game",
    "custom_battle",
    "options",
    "back",
    "done",
    "camp",
    "reports",
    "character",
    "notes",
    "note_before",
    "note_after",
    "turn_page",
    "raise_attribute",
    "raise_skill",
    "raise_proficiency",
    "reset",
    "next_hero",
    "previous_hero",
    "inventory",
    "party",
    "move_up",
    "move_down",
    "promote",
    "talk_to",
    "go_over",
    "divisions",
    "close",
    "classify",
    "rename_class",
    "show_upgrades",
    "bag",
    "theirs",
    "own_0",
    "own_1",
    "own_2",
    "own_3",
    "own_4",
    "own_5",
    "own_6",
    "own_7",
    "own_8",
    "own_9",
    "their_0",
    "their_1",
    "their_2",
    "their_3",
    "their_4",
    "their_5",
    "their_6",
    "their_7",
    "their_8",
];

impl World {
    /// Plays with a module from here on. What its `module.ini` and its `module_config.ini` say about the engine counts
    /// more than what the engine begins with.
    pub fn enter(&mut self, module: Module) {
        self.parameters.take_back(|by| matches!(by, By::Module(_)));
        let settings = &module.machine.data().settings;
        let values: Vec<_> = (self.parameters.iter())
            .filter_map(|present| match present.parameter.origin {
                Origin::File("module.ini" | "module_config.ini", key) => {
                    let written = || settings.get(other_spelling(key)?);
                    let value = settings.get(key).or_else(written)?.trim().parse::<f64>().ok()?;
                    Some((present.parameter.name.clone(), value))
                }
                _ => None,
            })
            .collect();
        for (parameter, value) in values {
            let set = self.parameters.set(By::Module(module.name.clone()), &parameter, value);
            debug_assert!(set.is_ok(), "{parameter} is in the list: {set:?}");
        }
        self.module = Some(module);
        self.rule();
    }

    /// Whether the player points at something: at the map, or at a screen that he can touch. The pointer has to be
    /// free then.
    pub fn wants_pointer(&self) -> bool {
        let wants = |module: &Module| module.on_map() || module.machine.screens.wants_pointer();
        self.module.as_ref().is_some_and(wants)
    }

    /// Hands the present rules to the scripts.
    pub(crate) fn rule(&mut self) {
        self.overlook.follow_parameters(&self.parameters);
        if let Some(module) = &mut self.module {
            module.machine.rules = Rules::of(&self.parameters);
            module.lines = self.parameters.value(MESSAGES) as usize;
            if let Some(mission) = &mut module.machine.mission {
                mission.follow(&self.parameters);
            }
        }
    }
}

/// The pictures that a module has in `meshes.txt` for the main menu and for loading, by their numbers there. One that is
/// not listed is the mesh that the game itself has for it.
fn backgrounds(folder: &openwarband_script::Folder) -> [Datum; 2] {
    let table = folder.table("meshes.txt").ok();
    let rows = table.as_ref().map_or(&[][..], |table| table.rows("meshes"));
    let listed =
        |id: &str| rows.iter().position(|row| row.text("id").is_some_and(|own| own.is(id)));
    let both = [
        ("mesh_main_menu_background", "main_menu_nord"),
        ("mesh_loading_background", "load_screen_2"),
    ];
    both.map(|(id, usual)| match listed(id) {
        Some(number) => Datum::Number(number as f64),
        None => Datum::Text(usual.to_owned()),
    })
}

/// What counts for nothing where the player has to agree.
const NOBODY: Touch = Touch { hand: Hand::Tool, since: 0.0 };

/// What the game does for scripts of all that they only tell it, see [`Machine::tells`].
pub const SHOWN: [&str; 11] = [
    "auto_save",
    "change_screen_controls",
    "change_screen_notes",
    "change_screen_options",
    "change_screen_view_character",
    "make_screenshot",
    "set_camera_follow_party",
    "set_show_crosshair",
    "set_show_use_tooltip",
    "shell_open_url",
    "show_hud",
];

/// Operations that keep something which nobody sees or hears yet.
pub const KEPT: [&str; 12] = [
    "agent_play_sound",
    "agent_set_footstep_sound",
    "agent_set_voice_sound",
    "agent_stop_sound",
    "cur_agent_set_banner_tableau_material",
    "item_set_horse_blood_color",
    "item_set_horse_blood_particles",
    "play_sound_at_position",
    "prop_instance_play_sound",
    "prop_instance_stop_sound",
    "set_ally_collision_threshold",
    "unlock_achievement",
];

impl Module {
    /// Reads the tables of a module. Its campaign begins with the first step.
    pub fn open(folder: &Path) -> Result<Self> {
        Self::open_translated(folder, Translation::default())
    }

    /// The same with its texts in another language.
    pub fn open_translated(
        folder: impl Into<openwarband_script::Folder>,
        translation: Translation,
    ) -> Result<Self> {
        let folder = folder.into();
        let machine = Machine::open_translated(&folder, translation)
            .map_err(|problem| Error::Input(problem.to_string()))?;
        let mut machine = Box::new(machine);
        machine.takes.extend(PRESSES.iter().chain(windows::PRESSES).map(|name| (*name).to_owned()));
        // Buttons for what the module does not have are off.
        let names = &machine.data().names;
        let has_camp = usize::try_from(CAMP).is_ok_and(|camp| camp < names.parties.len());
        let has_reports = names.menus.iter().any(|menu| menu == REPORTS);
        let bar = [("camp", has_camp), ("reports", has_reports)];
        machine.takes.extend(bar.iter().filter(|(_, has)| *has).map(|(press, _)| (*press).into()));
        Ok(Self {
            name: folder.name(),
            folder: folder.path().to_owned(),
            machine,
            begun: false,
            shows_scenes: false,
            wants_mission: false,
            mouse: [0.0; 2],
            shelf: None,
            acts: vec![],
            pointer: Hand::Tool,
            held: NOBODY,
            entered: None,
            window: [1000.0, 750.0],
            first_menu: false,
            before: None,
            quits: false,
            saves: None,
            wishes: Wishes::default(),
            hides_crosshair: false,
            hidden_hints: BTreeSet::new(),
            front: Front::Menu,
            saved: vec![],
            plugins: String::new(),
            notice: String::new(),
            backgrounds: backgrounds(&folder),
            trouble: String::new(),
            asks: false,
            reopens: false,
            reopen: None,
            said: vec![],
            given: Data::new(),
            chosen: vec![],
            followed: None,
            date: (-1, String::new()),
            windows: Windows::default(),
            front_options: false,
            slot: None,
            fresh: None,
            recent: VecDeque::new(),
            lines: 0,
            clock: 0.0,
            ahead: Ahead::default(),
            hides_status: false,
            looks: [0.0; 2],
            others: None,
            online: None,
        })
    }

    /// Goes on with a saved game instead of a new campaign.
    pub fn go_on(&mut self, file: &[u8]) -> Result<()> {
        self.keep_fresh();
        self.machine.load(file).map_err(|problem| Error::Input(problem.to_string()))?;
        (self.begun, self.first_menu) = (true, false);
        Ok(())
    }

    /// Whether the player sees the map of the campaign, with or without a menu over it.
    pub fn on_map(&self) -> bool {
        let campaign = &self.machine.state.campaign;
        self.begun
            && !self.wants_mission
            && self.machine.mission.is_none()
            && campaign.shown.making == Making::Done
            && campaign.party(0).is_some()
    }

    /// Whether nothing lies over the map that the player has to answer first.
    pub(crate) fn is_free(&self) -> bool {
        !self.machine.waits_for_player() && !self.presents()
    }

    /// Whether a presentation is open that the player can touch.
    pub(crate) fn presents(&self) -> bool {
        let screens = self.machine.screens.screens();
        screens.iter().any(|screen| screen.presentation >= 0 && !screen.read_only)
    }

    /// Whether something of a screen lies over a place, such as the bar below the map.
    pub(crate) fn covers(&self, place: [f32; 2]) -> bool {
        let Some(shelf) = &self.shelf else { return false };
        let drawn = draw(&self.machine.screens, &**shelf, self.window);
        drawn.spots.iter().any(|spot| spot.has(place))
    }

    /// Shows how the player is while he is in a scene, and what was said to him.
    fn show_status(&mut self) {
        let machine = &mut *self.machine;
        let talks = machine.state.campaign.shown.talk.is_some();
        let mission = machine.mission.as_ref().filter(|_| !talks && !self.hides_status);
        let online = &machine.online;
        let has_crosshair = match online.role {
            Role::Alone => !self.hides_crosshair,
            _ => online.hosting.setting(Setting::Crosshair) != 0,
        };
        let status = mission.and_then(|mission| status::data(mission, &self.ahead, has_crosshair));
        machine.show_screen("battle", status.as_ref());
        let line = |said: &Said| {
            let age = self.clock - said.at;
            let colour = said.color.unwrap_or(0xff_ffff);
            let line = [
                ("text", Datum::Text(said.text.clone())),
                ("colour", Datum::Number(colour.into())),
                ("age", Datum::Number(age)),
            ];
            Data::from(line.map(|(name, datum)| (name.to_owned(), datum)))
        };
        let new = self.recent.iter().rev().take(self.lines);
        let new = new.take_while(|said| self.clock - said.at < SEEN_FOR);
        let mut lines: Vec<_> = new.map(line).collect();
        lines.reverse();
        let data = Data::from([("messages".to_owned(), Datum::Lines(lines.clone()))]);
        let is_seen = !lines.is_empty() && !self.hides_status;
        machine.show_screen("messages", is_seen.then_some(&data));
    }

    /// Shows the bar below the map as long as the player sees that.
    fn show_bar(&mut self) {
        if !self.on_map() {
            return self.machine.show_screen("map", None);
        }
        let hour = self.machine.state.campaign.hours as i64;
        if self.date.0 != hour {
            self.date = (hour, self.machine.date_text());
        }
        let time = map::time_of_day(self.machine.hour_of_day());
        let [time, doing] = [time, self.doing()].map(|(name, text)| {
            let text = self.machine.words.text(name).unwrap_or(text);
            Datum::Text(text.to_owned())
        });
        // To a tenth of a degree, so that the bar is not laid anew for less.
        let angle = |angle: f64| Datum::Number((angle.to_degrees() * 10.0).round() / 10.0);
        let data = [
            ("date", Datum::Text(self.date.1.clone())),
            ("time", time),
            ("doing", doing),
            ("heading", angle(self.looks[0])),
            ("tilt", angle(self.looks[1])),
        ];
        let data: Data = data.map(|(name, datum)| (name.to_owned(), datum)).into();
        self.machine.show_screen("map", Some(&data));
    }

    /// What the player's party does while it goes nowhere: the name of the words in `ui.csv`, and what they say without it.
    fn doing(&self) -> (&'static str, &'static str) {
        let campaign = &self.machine.state.campaign;
        match (campaign.rest, campaign.aim) {
            (Some(_), _) => ("ui_waiting", "Waiting."),
            (None, Some(_)) => ("", ""),
            (None, None) if self.machine.waits => ("ui_waiting", "Waiting."),
            (None, None) => ("ui_paused", "Paused"),
        }
    }

    /// Width and height of the window, in points.
    pub(crate) fn window(&self) -> [f32; 2] {
        self.window
    }

    pub(crate) fn take_followed(&mut self) -> Option<(i64, bool)> {
        self.followed.take()
    }

    /// Takes in what the player has done in this step.
    pub(crate) fn hear(&mut self, events: &[Event]) {
        let keys = &mut self.machine.keys;
        self.mouse = [0.0; 2];
        let touches = self.machine.screens.wants_pointer();
        self.entered = None;
        for event in events {
            if let ("window", Change::Move(size)) = (event.key.name(), event.change)
                && size.iter().all(|edge| *edge >= 1.0)
            {
                self.window = size.map(|edge| edge as f32);
            }
            if touches {
                self.acts.extend(act(event).map(|act| (act, event.hand)));
            }
            if let ("mouse", Change::Move([right, down])) = (event.key.name(), event.change) {
                self.mouse = [self.mouse[0] + right, self.mouse[1] + down];
            }
            if let ("wheel", Change::Move([_, up])) = (event.key.name(), event.change)
                && up != 0.0
            {
                keys.clicked.insert(if up > 0.0 { WHEEL_UP } else { WHEEL_DOWN });
            }
            let Some((_, number)) = KEYS.iter().find(|(name, _)| *name == event.key.name()) else {
                continue;
            };
            match event.change {
                Change::Down => {
                    if *number == windows::ENTER {
                        self.entered = self.entered.max(Some(event.hand));
                    }
                    keys.down.insert(*number);
                    keys.clicked.insert(*number);
                }
                Change::Up | Change::Lost => {
                    keys.down.remove(number);
                    keys.released.insert(*number);
                }
                Change::Move(_) => {}
            }
        }
    }

    /// Lets a step pass. The answer is what the module has to say to the player, line by line.
    pub(crate) fn step(&mut self, milliseconds: f64) -> Vec<String> {
        if !self.first_menu && !self.begun {
            self.begin();
        }
        self.touch();
        self.hear_windows();
        self.step_online();
        self.machine.step(milliseconds);
        self.settle();
        if self.first_menu {
            self.show_first();
        }
        self.show_bar();
        self.ask_player();
        self.show_windows();
        self.show_options_page();
        self.clock += milliseconds / 1000.0;
        let lines = self.told();
        self.show_status();
        lines
    }

    /// Lets others play along from now on. `keeps` is the folder with what the server remembers. Nobody has to play
    /// at this machine.
    pub fn open_house(
        &mut self,
        keeps: &Path,
        address: Option<SocketAddr>,
        player: Option<Newcomer>,
    ) -> Result<(), Words> {
        let house = House::open(&mut self.machine, keeps, address, player)?;
        // There is no campaign as long as others are here.
        self.begun = true;
        self.others = Some(Others::Server(Box::new(house)));
        Ok(())
    }

    /// Goes to a server.
    pub fn go_to(&mut self, address: SocketAddr, key: &Key, who: Visitor) -> Result<(), Words> {
        self.leave();
        // What a server does to the campaign does not last.
        self.before.get_or_insert_with(|| Box::new(self.machine.state.clone()));
        self.others = Some(Others::Guest(Box::new(Away::go(&self.machine, address, key, who)?)));
        Ok(())
    }

    /// Lets the player go to servers.
    pub fn set_online(&mut self, online: Online) {
        self.machine.takes.extend(["multiplayer", "find_servers", "join"].map(str::to_owned));
        self.online = Some(Box::new(online));
    }

    /// Shows which servers there are.
    fn show_servers(&mut self) {
        self.front = Front::Servers;
        self.online.iter_mut().for_each(|online| online.look(true));
    }

    /// Goes to the server that the player has written or chosen on the screen `multiplayer`.
    fn join(&mut self) {
        let machine = &self.machine;
        let text = |name: &str| match machine.screens.state(&machine.pages, "multiplayer", name) {
            Some(Datum::Text(text)) => text.clone(),
            _ => String::new(),
        };
        let [address, password, name] = ["address", "password", "name"].map(text);
        let Some(online) = self.online.as_mut().filter(|_| !address.trim().is_empty()) else {
            return;
        };
        if !name.trim().is_empty() {
            online.name = name.trim().to_owned();
        }
        online.go(&address, &password);
    }

    /// Lets the way to a server go on. What has come of it is told where the player looks.
    fn step_online(&mut self) {
        let Some(mut online) = self.online.take() else { return };
        let before = online.trouble.clone();
        online.step(Instant::now(), self);
        if online.trouble != before && !online.trouble.en.is_empty() {
            self.said.push(online.trouble.to_string());
        }
        self.online = Some(online);
    }

    /// Ends the game with others.
    pub fn leave(&mut self) {
        let Some(mut others) = self.others.take() else { return };
        others.leave(&mut self.machine);
        self.machine.close();
        self.machine.mission = None;
        self.wants_mission = false;
    }

    /// Runs a line of the console of the server, and gives the answer.
    pub fn command(&mut self, line: &str) -> Result<Words, Words> {
        let Some(Others::Server(house)) = &mut self.others else {
            return Err(say!("this is not a server", "这里不是服务器"));
        };
        let House { console, server, .. } = &mut **house;
        console.run(Instant::now(), line, server, &mut self.machine)
    }

    fn begin(&mut self) {
        self.begun = false;
        if let Some(before) = self.before.take() {
            self.machine.state = *before;
        }
        self.keep_fresh();
        self.begun = true;
        self.slot = None;
        self.machine.begin();
    }

    /// Keeps the campaign as it is before it has begun, for the one behind the present one.
    pub(crate) fn keep_fresh(&mut self) {
        if !self.begun || self.fresh.is_none() {
            let first = self.before.as_deref().unwrap_or(&self.machine.state);
            self.fresh = Some(Box::new(first.clone()));
        }
    }

    /// Whether there is a campaign of the player's own, which he can save.
    pub(crate) fn is_campaign(&self) -> bool {
        self.begun
            && self.before.is_none()
            && self.others.is_none()
            && self.machine.mission.is_none()
    }

    /// Leaves the campaign for the main menu.
    pub(crate) fn leave_campaign(&mut self) {
        self.machine.close();
        (self.machine.mission, self.wants_mission) = (None, false);
        self.windows = Windows::default();
        self.machine.holds = false;
        // The next one begins as if there had been none.
        self.before = self.fresh.take();
        (self.begun, self.first_menu, self.front, self.slot) = (false, true, Front::Menu, None);
    }

    /// Does what the player has done on the screens. Each time they lie where the act before has left them.
    fn touch(&mut self) {
        let acts = std::mem::take(&mut self.acts);
        let Some(shelf) = self.shelf.clone() else { return };
        for (act, hand) in acts {
            match act {
                Act::Move(_) => self.pointer = hand,
                Act::Down(0) => self.held = Touch { hand, since: self.clock },
                _ => {}
            }
            // Everything that belongs to a click counts, from the way of the pointer to letting go.
            let hand = hand.max(self.pointer).max(self.held.hand);
            let touch = Touch { hand, ..self.held };
            if act == Act::Up(0) {
                self.held = NOBODY;
            }
            let spots = draw(&self.machine.screens, &*shelf, self.window).spots;
            let press = self.machine.touch(&act, &spots);
            // Something about the state of its page may have changed as well.
            self.touch_windows();
            press.into_iter().for_each(|press| self.press(press, touch));
        }
    }

    /// Does what the player has pressed on a screen of the engine.
    fn press(&mut self, press: Press, touch: Touch) {
        if self.press_window(&press, touch) || self.open_by_name(&press.name) {
            return;
        }
        match press.name.as_str() {
            "new_game" => self.begin(),
            "load_game" => {
                self.refuse_load(String::new());
                self.saved = self.saved_games();
                self.front = Front::Saves;
            }
            "options" => self.front = Front::Options,
            "multiplayer" if self.online.is_some() => self.show_servers(),
            "find_servers" => self.online.iter_mut().for_each(|online| online.look(true)),
            "join" => self.join(),
            "back" | "done" => {
                self.front = Front::Menu;
                self.online.iter_mut().for_each(|online| online.look(false));
            }
            "restore" => self.with_save(Self::load_game),
            "restore_all_the_same" => self.with_save(Self::load_all_the_same),
            "delete_save" => self.with_save(Self::delete_game),
            "choose_save" => self.refuse_load(String::new()),
            "custom_battle" => {
                // What it does to the campaign does not last.
                self.before.get_or_insert_with(|| Box::new(self.machine.state.clone()));
                self.machine.quick_start();
                self.open_presentation(CUSTOM_BATTLE);
            }
            "credits" => self.open_presentation(CREDITS),
            "quit" => self.quits = true,
            "camp" if self.is_free() => self.machine.camp(),
            "reports" if self.is_free() => self.show_reports(),
            "camp" | "reports" => {}
            // Everything else on the options is one of them.
            _ => self.chosen.push((press.name, press.value)),
        }
        self.show_first();
        self.show_options_page();
    }

    /// What the uppermost screen says, and what the player can do there.
    pub fn reading(&self) -> Option<Reading> {
        self.machine.screens.read()
    }

    /// Something of the uppermost screen, by its name, by what stands on it or else beside it, and in which line there
    /// are several.
    fn handle(&self, what: &str, line: usize, is_field: bool) -> Result<Handle, Words> {
        let handles = self.reading().map(|reading| reading.handles).unwrap_or_default();
        let handles = handles.into_iter().filter(|handle| (handle.kind == "field") == is_field);
        let handles: Vec<_> = handles.collect();
        let is = |name: &str| !name.is_empty() && name.eq_ignore_ascii_case(what.trim());
        let find = |of: fn(&Handle) -> &str| {
            handles.iter().filter(|handle| is(of(handle))).nth(line.max(1) - 1)
        };
        let found = find(|handle| &handle.name)
            .or_else(|| find(|handle| &handle.text))
            .or_else(|| find(|handle| &handle.beside));
        let Some(handle) = found else {
            let named = |handle: &Handle| match handle.name.is_empty() {
                true => handle.text.clone(),
                false => handle.name.clone(),
            };
            let mut names: Vec<_> = handles.iter().map(named).collect();
            names.dedup();
            let there = names.join(", ");
            return Err(say!(
                "there is no `{what}` in line {line}. There are: {there}",
                "第 {line} 行没有 `{what}`。现在有：{there}"
            ));
        };
        if !handle.is_on {
            return Err(say!("`{what}` is off now", "`{what}` 现在按不了"));
        }
        Ok(handle.clone())
    }

    /// Presses a button of the uppermost screen, or gives a number or a choice there this value. What is for the player
    /// alone stays with him.
    pub fn press_on_screen(
        &mut self,
        what: &str,
        line: usize,
        value: Option<f64>,
    ) -> Result<(), Words> {
        let handle = self.handle(what, line, false)?;
        let on_options = self.reading().is_some_and(|reading| reading.name == "options");
        let name = handle.name.as_str();
        // Whether things may be lost is a question of the game. All others are for the player himself.
        let answers = ["say_yes", "say_no"].contains(&name) && self.asks_about_goods();
        // What the engine does not take is for a plugin or a script.
        if self.machine.takes.contains(name) && !FOR_AGENTS.contains(&name) && !answers
            || on_options && !["back", "done"].contains(&name)
        {
            return Err(say!("only the player can press `{what}`", "`{what}` 只有玩家自己能按"));
        }
        let screens = &mut self.machine.screens;
        let happened = match value {
            Some(value) => screens.set_handle(&handle, value),
            None => screens.press_handle(&handle),
        };
        self.happen(happened);
        Ok(())
    }

    /// Writes something into a field of the uppermost screen.
    pub fn write_on_screen(&mut self, field: &str, text: &str) -> Result<(), Words> {
        let handle = self.handle(field, 1, true)?;
        let happened = self.machine.screens.write_handle(&handle, text);
        self.happen(happened);
        Ok(())
    }

    /// Something has happened that a tool has done. It moves the pointer as well.
    fn happen(&mut self, happened: Vec<Happened>) {
        (self.pointer, self.held) = (Hand::Tool, NOBODY);
        let press = self.machine.hear_of(happened);
        self.touch_windows();
        press.into_iter().for_each(|press| self.press(press, NOBODY));
        self.look_again();
    }

    /// Does what scripts have asked for, and shows what is open now to somebody who looks between two steps.
    pub fn look_again(&mut self) {
        self.settle();
        self.touch_windows();
        self.show_windows();
        self.show_bar();
    }

    /// Does something with the saved game that the player has chosen. What goes wrong is told there.
    fn with_save(&mut self, does: fn(&mut Self, &str) -> Result<()>) {
        let machine = &self.machine;
        let Some(Datum::Text(slot)) = machine.screens.state(&machine.pages, "load_game", "chosen")
        else {
            return;
        };
        let slot = slot.clone();
        if slot.is_empty() {
            return;
        }
        self.asks = false;
        self.trouble = does(self, &slot).err().map(|error| error.to_string()).unwrap_or_default();
        self.saved = self.saved_games();
    }

    /// The campaign of a saved game goes on.
    pub(crate) fn goes_on(&mut self) {
        (self.begun, self.before, self.front) = (true, None, Front::Menu);
        self.settle();
    }

    /// The two keys for each thing that the player can do, as they are shown.
    pub(crate) fn keys_shown(&self) -> Vec<Data> {
        let keys = &self.machine.keys;
        let line = |(key, name, usual): (i64, &str, &str)| {
            let [first, second] = [false, true].map(|other| keys.name(key, other));
            let text = self.machine.words.text(name).unwrap_or(usual).to_owned();
            // As the original shows that there is none.
            let [first, second] =
                [first, second].map(|key| if key.is_empty() { "/".into() } else { key });
            let texts = [("text", text), ("first", first), ("second", second)];
            texts.map(|(name, text)| (name.to_owned(), Datum::Text(text))).into()
        };
        GAME_KEYS.iter().copied().map(line).collect()
    }

    fn show_reports(&mut self) {
        let names = &self.machine.data().names.menus;
        if let Some(number) = names.iter().position(|menu| menu == REPORTS) {
            let opened = self.machine.call("jump_to_menu", &[Handed::Number(number as i64)]);
            debug_assert!(opened.is_ok(), "{opened:?}");
            self.machine.settle();
        }
    }

    fn open_presentation(&mut self, number: i64) {
        // It is the only one that is asked for, so there is room.
        let asked = self.machine.screens.ask(number);
        debug_assert!(asked.is_ok(), "{asked:?}");
    }

    /// Shows the main menu if there is nothing else.
    fn show_first(&mut self) {
        let is_free = !self.begun
            && self.others.is_none()
            && !self.wants_mission
            && self.machine.mission.is_none()
            && !self.machine.screens.has_presentations();
        let online = self.online.as_ref().filter(|_| is_free && self.front == Front::Servers);
        let servers = online.map(|online| online.data(self));
        self.machine.show_screen("multiplayer", servers.as_ref());
        let machine = &mut self.machine;
        let busy = self.begun
            || self.others.is_some()
            || self.wants_mission
            || machine.mission.is_some()
            || machine.screens.has_presentations();
        let shown = |front| !busy && self.front == front;
        let games = shown(Front::Saves).then(|| {
            let lines = self.saved.iter().map(SavedGame::told).collect();
            let trouble = Datum::Text(self.trouble.clone());
            let missing = Datum::Number(f64::from(u8::from(self.asks)));
            Data::from([
                ("saves".to_owned(), Datum::Lines(lines)),
                ("trouble".to_owned(), trouble),
                ("missing".to_owned(), missing),
            ])
        });
        let menu = shown(Front::Menu).then(|| {
            let version = Datum::Text(concat!("v", env!("CARGO_PKG_VERSION")).to_owned());
            let plugins = Datum::Text(self.plugins.clone());
            let notice = Datum::Text(self.notice.clone());
            Data::from([
                ("version".to_owned(), version),
                ("plugins".to_owned(), plugins),
                ("notice".to_owned(), notice),
                ("background".to_owned(), self.backgrounds[0].clone()),
            ])
        });
        machine.show_screen("main_menu", menu.as_ref());
        machine.show_screen("load_game", games.as_ref());
        self.front_options = shown(Front::Options);
    }

    /// The options lie behind the main menu, or over the game.
    fn show_options_page(&mut self) {
        let is_seen = self.shows_options() || self.first_menu && self.front_options;
        self.machine.show_screen("options", is_seen.then_some(&self.given));
    }

    /// Does what scripts have asked for. The campaign goes on without scenes if nobody shows them. Nothing lets the
    /// player choose a face yet.
    pub fn settle(&mut self) {
        self.machine.settle();
        if self.machine.take_mission() {
            match self.shows_scenes {
                true => self.wants_mission = true,
                false => self.machine.back(),
            }
        }
        if self.machine.state.campaign.shown.making == Making::Character && !self.make_character() {
            self.machine.character_is_made();
        }
    }

    /// What whoever has the window does for scripts now.
    pub fn take_errands(&mut self) -> Vec<Errand> {
        self.wishes.take()
    }

    /// What scripts have said to the player, and what is wrong with them, since the last time.
    pub fn told(&mut self) -> Vec<String> {
        let events = self.machine.take_events();
        if events.iter().any(|event| matches!(event, Told::Asked { operation: "auto_save", .. })) {
            let name = |troop: &openwarband_script::Troop| troop.name.clone();
            let title = self.machine.state.campaign.troops.first().map(name).unwrap_or_default();
            if self.saves.is_some()
                && let Err(error) = self.save_game("auto", &title)
            {
                self.said.push(error.to_string());
            }
        }
        let events = events.into_iter();
        let mut asked = vec![];
        let (recent, at) = (&mut self.recent, self.clock);
        let (hides_status, hides_crosshair) = (&mut self.hides_status, &mut self.hides_crosshair);
        let (hidden_hints, wishes) = (&mut self.hidden_hints, &mut self.wishes);
        let (saves, mut unanswered) = (self.saves.as_deref(), 0);
        let followed = &mut self.followed;
        let said = events.filter_map(|event| match event {
            Told::Message { text, color, .. } => {
                recent.push_back(Said { text: text.clone(), color, at });
                Some(text)
            }
            Told::Asked { operation: "show_hud", values } => {
                *hides_status = matches!(values.first(), Some(Handed::Number(0)));
                None
            }
            Told::Asked { operation: "set_show_crosshair", values } => {
                *hides_crosshair = wishes::number(&values, 0) == Some(0);
                None
            }
            Told::Asked { operation: "set_show_use_tooltip", values } => {
                let (kind, shown) = (wishes::number(&values, 0)?, wishes::number(&values, 1));
                _ = match shown.unwrap_or(0) {
                    0 => hidden_hints.insert(kind),
                    _ => hidden_hints.remove(&kind),
                };
                None
            }
            Told::Asked { operation: "shell_open_url", values } => {
                wishes.address(wishes::text(&values, 0)?).err().map(|why| why.to_string())
            }
            Told::Asked { operation: "make_screenshot", values } => {
                let (format, name) = (wishes::number(&values, 0)?, wishes::text(&values, 1)?);
                wishes.picture(saves, format, name).err().map(|why| why.to_string())
            }
            // Nothing goes to web pages, and a script that waits for an answer hears that.
            Told::Asked { operation: "send_message_to_url", .. } => {
                unanswered += 1;
                None
            }
            Told::Asked { operation, values } if windows::is_asked_for(operation) => {
                asked.push((operation, values));
                None
            }
            Told::Asked { operation: "set_camera_follow_party", values } => {
                let at_once = wishes::number(&values, 1).unwrap_or(0) != 0;
                *followed = Some((wishes::number(&values, 0)?, at_once));
                None
            }
            _ => None,
        });
        let mut lines: Vec<_> = said.collect();
        (0..unanswered).for_each(|_| self.machine.url_response("ERROR"));
        for request in self.machine.take_requests() {
            self.machine.answer_request(request.number, None);
        }
        for (operation, values) in asked {
            self.open_by_script(operation, &values);
        }
        let own =
            self.said.iter().map(|text| Said { text: text.clone(), color: None, at: self.clock });
        self.recent.extend(own);
        lines.append(&mut self.said);
        self.recent.drain(..self.recent.len().saturating_sub(MOST_RECENT));
        lines.extend(self.machine.new_mistakes().iter().map(|mistake| mistake.said().to_string()));
        lines
    }
}

/// What an event means on a screen.
fn act(event: &Event) -> Option<Act> {
    let button = ["mouse_left", "mouse_right", "mouse_middle"];
    let button = button.iter().position(|name| *name == event.key.name()).map(|n| n as u8);
    match (event.key.name(), event.change, button) {
        (_, Change::Down, Some(button)) => Some(Act::Down(button)),
        (_, Change::Up | Change::Lost, Some(button)) => Some(Act::Up(button)),
        ("pointer", Change::Move(place), _) => Some(Act::Move(place.map(|v| v as f32))),
        ("wheel", Change::Move([_, up]), _) => Some(Act::Wheel(up as f32)),
        ("letter", Change::Move([number, _]), _) => match char::from_u32(number as u32)? {
            '\u{8}' => Some(Act::Erase),
            letter if letter.is_control() => None,
            letter => Some(Act::Write(letter.to_string())),
        },
        _ => None,
    }
}
