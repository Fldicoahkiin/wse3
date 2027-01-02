//! What controls are put together from: meshes of the game, texts, and where they lie. A file says it, see
//! `original/controls.lua`.

use crate::{
    Color, Flags, Kind, Part, Place,
    page::{self, Given, wrong},
    spots::Zone,
};
use openwarband_table::{Kind as Is, Problem, Table, Value, meant, parse, say, short};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

/// What the controls of the original look like. An author can take this file as a start.
pub const ORIGINAL_CONTROLS: &str = include_str!("../original/controls.lua");

const BLACK: Color = [0.0, 0.0, 0.0, 1.0];

/// Names of the controls that a file can have.
const CONTROLS: [&str; 27] = [
    "button",
    "medium",
    "long",
    "page_tab",
    "short",
    "plus",
    "member",
    "slot",
    "worn",
    "tab",
    "saved_game",
    "map_button",
    "check",
    "wide_number",
    "answer",
    "game_button",
    "in_game_button",
    "image_button",
    "check_box",
    "slider",
    "progress",
    "number_box",
    "simple_text_box",
    "text_box",
    "combo",
    "list_box",
    "combo_label",
];
const SCROLL_BAR: &str = "scroll_bar";
const PLATE: &str = "plate";

/// The parts of a control, and what each can have besides `at` and `scale`.
const PARTS: [(&str, &[&str]); 5] = [
    ("plate", &["mesh", "beyond", "alpha"]),
    (
        "picture",
        &["mesh", "over", "held", "on", "touch", "slides", "fills", "lies", "hidden", "alpha"],
    ),
    ("text", &["text", "align", "colour", "over", "off", "most"]),
    ("box", &["step", "open"]),
    ("bar", &["mesh", "wide", "ends", "handle"]),
];

/// A part of a control, as its file has it.
#[derive(Clone, Debug, PartialEq)]
struct Element {
    at: Place,
    scale: Place,
    shows: Shows,
}

#[derive(Clone, Debug, PartialEq)]
enum Shows {
    Picture {
        /// The usual mesh, and those under the pointer, while it is pressed, and while it is on.
        meshes: [Option<String>; 4],
        touch: Option<Zone>,
        slides: Option<f32>,
        fills: bool,
        lies: bool,
        hidden: bool,
        alpha: f32,
    },
    Text {
        text: String,
        flags: Flags,
        color: Option<Color>,
        over: Option<Color>,
        off: Option<Color>,
        most: f32,
    },
    /// Its parts once for each thing to choose from.
    Items {
        step: f32,
        open: bool,
        each: Vec<Element>,
    },
    Bar(Bar),
    Plate(Plate),
}

/// An upright bar beside what scrolls: a lower end, a middle and an upper end.
/// What lies behind words that belong to something else, such as a name or what a thing is good for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plate {
    /// Its corners: upper left, upper right, lower right and lower left.
    pub meshes: [String; 4],
    pub scale: Place,
    /// How far it reaches beyond the words, across and up.
    pub beyond: Place,
    /// Of the black between the corners.
    pub alpha: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bar {
    pub meshes: [String; 3],
    /// From the lower right corner of what scrolls.
    pub at: Place,
    pub wide: f32,
    pub ends: f32,
    /// It is as long as the share that is seen, and otherwise as high as what scrolls.
    pub handle: bool,
}

/// What all controls look like.
#[derive(Clone, Debug, PartialEq)]
pub struct Controls {
    all: BTreeMap<String, Vec<Element>>,
}

impl Default for Controls {
    fn default() -> Self {
        Self::original().as_ref().clone()
    }
}

type Answer<T> = Result<T, Problem>;

fn flag(table: &Table, name: &str) -> Answer<bool> {
    page::truth(table, name)
}

fn text(table: &Table, name: &str) -> Answer<Option<String>> {
    match table.get(name) {
        None => Ok(None),
        Some(Value { kind: Is::Text(text), .. }) => Ok(Some(text.clone())),
        Some(value) => Err(wrong(value, name, "a text", "文字")),
    }
}

/// One of some words.
fn word<T: Copy>(table: &Table, name: &str, words: &[(&'static str, T)]) -> Answer<Option<T>> {
    let (Some(value), Some(text)) = (table.get(name), text(table, name)?) else { return Ok(None) };
    let found = words.iter().find(|(known, _)| *known == text);
    found.map(|(_, meaning)| Some(*meaning)).ok_or_else(|| {
        let text = short(&text);
        let what = say!("`{name}` cannot be `{text}`", "`{name}` 不能写 `{text}`");
        Problem::new(value.line, what).hint(meant(&text, words.iter().map(|(known, _)| *known)))
    })
}

fn element(value: &Value) -> Answer<Element> {
    let (table, kind) = page::kind_of(value, &["at", "scale"], &PARTS)?;
    let given = Given::default();
    let pair = |name: &str| -> Answer<Option<Place>> {
        table.get(name).map_or(Ok(None), |value| page::pair(value, name, &given))
    };
    let number = |name: &str| -> Answer<Option<f32>> {
        let number = table.get(name).map_or(Ok(None), |value| page::number(value, name, &given));
        Ok(number?.map(|number| number as f32))
    };
    let color = |name: &str| -> Answer<Option<Color>> {
        table.get(name).map_or(Ok(None), |value| page::colour(value, name, &given))
    };
    let need = |name: &str| {
        Problem::new(value.line, say!("`{kind}` needs `{name}`", "`{kind}` 要写 `{name}`"))
    };
    let shows = match kind {
        "picture" => Shows::Picture {
            meshes: [
                Some(text(table, "mesh")?.ok_or_else(|| need("mesh"))?),
                text(table, "over")?,
                text(table, "held")?,
                text(table, "on")?,
            ],
            touch: word(
                table,
                "touch",
                &[
                    ("whole", Zone::Whole),
                    ("less", Zone::Less),
                    ("more", Zone::More),
                    ("item", Zone::Item(0)),
                    ("track", Zone::Track),
                    ("typing", Zone::Typing),
                ],
            )?,
            slides: number("slides")?,
            fills: flag(table, "fills")?,
            lies: flag(table, "lies")?,
            hidden: flag(table, "hidden")?,
            alpha: number("alpha")?.unwrap_or(1.0),
        },
        "text" => Shows::Text {
            text: text(table, "text")?.ok_or_else(|| need("text"))?,
            flags: word(
                table,
                "align",
                &[("left", Flags::LEFT), ("center", Flags::CENTER), ("right", Flags::RIGHT)],
            )?
            .unwrap_or(Flags::CENTER),
            color: color("colour")?,
            over: color("over")?,
            off: color("off")?,
            most: number("most")?.unwrap_or(f32::INFINITY),
        },
        "box" => Shows::Items {
            step: number("step")?.unwrap_or(0.0),
            open: flag(table, "open")?,
            each: table.listed[1..].iter().map(element).collect::<Answer<_>>()?,
        },
        _ => {
            let all = || match kind {
                "plate" => need("mesh = { \"…\", \"…\", \"…\", \"…\" }"),
                _ => need("mesh = { \"…\", \"…\", \"…\" }"),
            };
            let Some(Value { kind: Is::Table(meshes), .. }) = table.get("mesh") else {
                return Err(all());
            };
            let names = meshes.listed.iter().map(|value| match &value.kind {
                Is::Text(name) => Ok(name.clone()),
                _ => Err(all()),
            });
            let names = names.collect::<Answer<Vec<_>>>()?;
            if kind == "plate" {
                Shows::Plate(Plate {
                    meshes: names.try_into().map_err(|_| all())?,
                    scale: pair("scale")?.unwrap_or([1.0; 2]),
                    beyond: pair("beyond")?.unwrap_or_default(),
                    alpha: number("alpha")?.unwrap_or(1.0),
                })
            } else {
                Shows::Bar(Bar {
                    meshes: names.try_into().map_err(|_| all())?,
                    at: pair("at")?.unwrap_or_default(),
                    wide: number("wide")?.ok_or_else(|| need("wide"))?,
                    ends: number("ends")?.unwrap_or(0.0),
                    handle: flag(table, "handle")?,
                })
            }
        }
    };
    let (at, scale) = (pair("at")?.unwrap_or_default(), pair("scale")?.unwrap_or([1.0; 2]));
    Ok(Element { at, scale, shows })
}

impl Controls {
    pub fn original() -> Arc<Self> {
        static ORIGINAL: OnceLock<Arc<Controls>> = OnceLock::new();
        let read = || {
            let mut controls = Controls { all: BTreeMap::new() };
            controls.change(ORIGINAL_CONTROLS).expect("the tests read it");
            Arc::new(controls)
        };
        ORIGINAL.get_or_init(read).clone()
    }

    /// Takes the controls that a file has in place of those that are there.
    pub fn change(&mut self, text: &str) -> Answer<()> {
        let table = parse(text)?;
        let mut all = self.all.clone();
        for (name, value) in &table.named {
            let known = || CONTROLS.iter().copied().chain([SCROLL_BAR, PLATE]);
            if !known().any(|known| known == name) {
                let name = short(name);
                let what = say!("there is no control `{name}`", "没有 `{name}` 这种控件");
                return Err(Problem::new(value.line, what).hint(meant(&name, known())));
            }
            let Is::Table(parts) = &value.kind else {
                return Err(wrong(value, name, "a table", "表"));
            };
            all.insert(name.clone(), parts.listed.iter().map(element).collect::<Answer<_>>()?);
        }
        self.all = all;
        Ok(())
    }

    fn get(&self, name: &str) -> &[Element] {
        self.all.get(name).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn plate(&self) -> Option<&Plate> {
        self.get(PLATE).iter().find_map(|element| match &element.shows {
            Shows::Plate(plate) => Some(plate),
            _ => None,
        })
    }

    pub(crate) fn bars(&self) -> impl Iterator<Item = &Bar> {
        self.get(SCROLL_BAR).iter().filter_map(|element| match &element.shows {
            Shows::Bar(bar) => Some(bar),
            _ => None,
        })
    }

    /// The letters of a button without a frame while the pointer is over it.
    pub(crate) fn over(&self) -> Option<Color> {
        self.get("button").iter().find_map(|element| match &element.shows {
            Shows::Text { over, .. } => *over,
            _ => None,
        })
    }

    /// The value of a slider when its handle is so far right of its place, in units of its size.
    pub(crate) fn slid(&self, part: &Part, right: f32) -> f64 {
        let slides = self.get("slider").iter().find_map(|element| match &element.shows {
            Shows::Picture { slides, .. } => *slides,
            _ => None,
        });
        let track = slides.unwrap_or(0.0).max(1e-3);
        let share = f64::from((right + track) / (2.0 * track)).clamp(0.0, 1.0);
        let value = part.least + (part.most - part.least) * share;
        ((value / part.step).round() * part.step).clamp(part.least, part.most)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Mesh {
    /// By its number in the module, and by its name in the files.
    Number(i64),
    Named(String),
}

/// A mesh of a control. Its place counts from that of the control, and both are stretched with it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bit {
    pub mesh: Mesh,
    pub at: Place,
    pub scale: Place,
    /// What touching it does.
    pub zone: Option<Zone>,
    /// False to have nothing drawn, and still be there.
    pub seen: bool,
    /// It was made upright, and lies on its left side.
    pub lies: bool,
    /// How much of it is seen, from 0 to 1.
    pub alpha: f32,
}

/// A text of a control.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub text: String,
    pub flags: Flags,
    pub at: Place,
    pub scale: Place,
    pub color: Color,
    /// It is made smaller until it is no wider than this, around the same middle.
    pub most: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Look {
    pub bits: Vec<Bit>,
    pub lines: Vec<Line>,
}

/// What the player is doing with a control.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Touch {
    /// What the pointer is over.
    pub over: Option<Zone>,
    /// What was pressed and is still held.
    pub held: Option<Zone>,
    /// Its list is open.
    pub open: bool,
    /// Keys write into it.
    pub typing: bool,
}

/// How far a value is from the least to the most.
fn share(part: &Part) -> f32 {
    let room = part.most - part.least;
    if room > 0.0 { ((part.value - part.least) / room).clamp(0.0, 1.0) as f32 } else { 0.0 }
}

/// What a list shows as chosen.
fn chosen(part: &Part) -> &str {
    let number = if part.value >= 0.0 { part.value as usize } else { usize::MAX };
    part.items.get(number).map_or("", String::as_str)
}

/// The colour of the letters of a text or of a button.
pub(crate) fn letters(part: &Part, touch: Touch, over: Option<Color>) -> Color {
    let is_on = matches!(part.kind, Kind::Button(_)) && part.value != 0.0;
    if (touch.over.is_some() || is_on) && part.enabled {
        part.hover.or(over).or(part.color).unwrap_or(BLACK)
    } else {
        part.color.unwrap_or(BLACK)
    }
}

/// The name that a control has in the file, and the meshes that its maker gives it.
fn control(kind: Kind) -> Option<(&'static str, [i64; 2])> {
    Some(match kind {
        Kind::Answer => ("answer", [0; 2]),
        Kind::GameButton => ("game_button", [0; 2]),
        Kind::InGameButton => ("in_game_button", [0; 2]),
        Kind::Styled(name) => (name, [0; 2]),
        Kind::Check => ("check", [0; 2]),
        Kind::WideNumber => ("wide_number", [0; 2]),
        Kind::ImageButton { up, down } => ("image_button", [up, down]),
        Kind::CheckBox { off, on } => ("check_box", [off, on]),
        Kind::Slider => ("slider", [0; 2]),
        Kind::Progress => ("progress", [0; 2]),
        Kind::NumberBox => ("number_box", [0; 2]),
        Kind::SimpleTextBox => ("simple_text_box", [0; 2]),
        Kind::TextBox => ("text_box", [0; 2]),
        Kind::Combo => ("combo", [0; 2]),
        Kind::ListBox => ("list_box", [0; 2]),
        Kind::ComboLabel => ("combo_label", [0; 2]),
        _ => return None,
    })
}

struct Looking<'a> {
    part: &'a Part,
    touch: Touch,
    meshes: [i64; 2],
    look: Look,
}

impl Looking<'_> {
    fn mesh(&self, name: &str) -> Mesh {
        match name {
            "{first}" => Mesh::Number(self.meshes[0]),
            "{second}" => Mesh::Number(self.meshes[1]),
            name => Mesh::Named(name.to_owned()),
        }
    }

    /// Adds a part. `item` is the thing to choose from that it is for, and lies at `from`.
    fn add(&mut self, element: &Element, from: Place, item: Option<(usize, &String)>) {
        let (part, touch) = (self.part, self.touch);
        let mut at = [from[0] + element.at[0], from[1] + element.at[1]];
        let mut scale = element.scale;
        match &element.shows {
            Shows::Picture { meshes, touch: zone, slides, fills, lies, hidden, alpha } => {
                let zone = zone.map(|zone| match (zone, item) {
                    (Zone::Item(_), Some((number, _))) => Zone::Item(number as u32),
                    _ => zone,
                });
                let over = zone.is_some() && touch.over == zone;
                let on = part.value != 0.0;
                let [usual, under, held, switched] = meshes.each_ref().map(Option::as_ref);
                let mesh = (switched.filter(|_| on))
                    .or(held.filter(|_| over && touch.held == zone))
                    .or(under.filter(|_| over))
                    .or(usual);
                let Some(mesh) = mesh.map(|name| self.mesh(name)) else { return };
                at[0] += slides.map_or(0.0, |slides| slides * (2.0 * share(part) - 1.0));
                if *fills {
                    scale[0] *= share(part);
                }
                let seen = !hidden || over;
                let (lies, alpha) = (*lies, *alpha);
                self.look.bits.push(Bit { mesh, at, scale, zone, seen, lies, alpha });
            }
            Shows::Text { text, flags, color, over, off, most } => {
                let text = match text.as_str() {
                    "{text}" if part.secret => "*".repeat(part.text.chars().count()),
                    "{text}" => part.text.clone(),
                    "{value}" => format!("{}", part.value),
                    "{chosen}" => chosen(part).to_owned(),
                    "{item}" => item.map(|(_, text)| text.clone()).unwrap_or_default(),
                    text => text.to_owned(),
                };
                let off = off.filter(|_| !part.enabled);
                let color = off.or(*color).unwrap_or_else(|| letters(part, touch, *over));
                let (flags, most) = (*flags, *most);
                self.look.lines.push(Line { text, flags, at, scale, color, most });
            }
            Shows::Items { step, open, each } => {
                if *open && !touch.open {
                    return;
                }
                for (number, item) in part.items.iter().enumerate() {
                    let from = [at[0], at[1] + step * number as f32];
                    each.iter().for_each(|element| self.add(element, from, Some((number, item))));
                }
            }
            Shows::Bar(_) | Shows::Plate(_) => {}
        }
    }
}

/// What a control looks like. Texts and meshes that are parts by themselves are none.
pub(crate) fn look(controls: &Controls, part: &Part, touch: Touch) -> Look {
    let Some((name, meshes)) = control(part.kind) else { return Look::default() };
    let mut looking = Looking { part, touch, meshes, look: Look::default() };
    controls.get(name).iter().for_each(|element| looking.add(element, [0.0; 2], None));
    looking.look
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_replaces_the_controls_that_it_has_and_no_others() {
        let original = Controls::original();
        let mut controls = Controls::default();
        let file = "return { game_button = { { \"text\", text = \"<{text}>\" } } }";
        controls.change(file).unwrap();
        assert_eq!(controls.get("game_button").len(), 1);
        assert_eq!(controls.get("slider"), original.get("slider"));
        let why = controls.change("return { slidr = {} }").unwrap_err().to_string();
        assert_eq!(why, "line 1: there is no control `slidr`\n    Did you mean `slider`?");
        let why = controls.change("return {\nslider = { { \"picture\", touch = \"track\" } } }");
        assert_eq!(why.unwrap_err().to_string(), "line 2: `picture` needs `mesh`");
    }

    #[test]
    fn every_control_has_a_look_in_the_original() {
        let original = Controls::original();
        assert!(CONTROLS.iter().all(|name| !original.get(name).is_empty()));
        assert_eq!(original.bars().count(), 2);
    }
}
