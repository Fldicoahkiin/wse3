//! Screens that are written in files: what stands in them, and what comes of it with something to show.
//!
//! A file only says what a screen looks like. Whoever opens it gives the texts, the lines of its lists and so on by
//! name, and hears of what is pressed by the names that the file has for it.

use crate::{Aim, Below, Color, Flags, Kind, Lamp, Lens, Opened, Place, Screen, Stand, View};
use openwarband_table::{Kind as Is, Problem, Table, Value, meant, parse, say, short};
use std::{collections::BTreeMap, sync::Arc};

/// Something that a screen is given.
#[derive(Clone, Debug, PartialEq)]
pub enum Datum {
    Text(String),
    Number(f64),
    /// The lines of a box, each with names of its own.
    Lines(Vec<Data>),
}

pub type Data = BTreeMap<String, Datum>;

/// What the screens of the engine look like in the original. An author can take these files as a start. The later ones
/// lie over the others.
pub const ORIGINAL: [(&str, &str); 18] = [
    ("battle", include_str!("../original/battle.lua")),
    ("load_game", include_str!("../original/load_game.lua")),
    ("main_menu", include_str!("../original/main_menu.lua")),
    ("map", include_str!("../original/map.lua")),
    ("menu", include_str!("../original/menu.lua")),
    ("talk", include_str!("../original/talk.lua")),
    ("character", include_str!("../original/character.lua")),
    ("inventory", include_str!("../original/inventory.lua")),
    ("party", include_str!("../original/party.lua")),
    ("divisions", include_str!("../original/divisions.lua")),
    ("notes", include_str!("../original/notes.lua")),
    ("escape", include_str!("../original/escape.lua")),
    ("save_game", include_str!("../original/save_game.lua")),
    ("question", include_str!("../original/question.lua")),
    ("options", include_str!("../original/options.lua")),
    ("messages", include_str!("../original/messages.lua")),
    ("loading", include_str!("../original/loading.lua")),
    ("performance", include_str!("../original/performance.lua")),
];

/// Screens on which the player agrees to something that a module wants of his computer. No module and no plugin can
/// change them: not by files of their own, and not by variables, texts or the look of controls. They lie over everything.
pub(crate) const SEALED: [(&str, &str); 1] = [("address", include_str!("../original/address.lua"))];

/// Something pressed or changed: what the file calls it, in which line of a box, and the value that it has now.
#[derive(Clone, Debug, PartialEq)]
pub struct Press {
    pub name: String,
    pub line: Option<usize>,
    pub value: f64,
}

/// What the texts of a file depend on.
pub struct Speech<'a> {
    /// The text of a name in the language files.
    pub words: &'a dyn Fn(&str) -> Option<String>,
    /// The language, by the name of its folder.
    pub language: &'a str,
    /// The presses that somebody takes. Buttons with others are off, and so is what changes a value that nobody gives.
    pub taken: &'a dyn Fn(&str) -> bool,
}

/// Names that every part can have.
const COMMON: [&str; 8] = ["name", "at", "scale", "colour", "alpha", "tooltip", "when", "follows"];
/// Names of the file itself.
const WHOLE: [&str; 4] = ["shape", "dark", "press", "start"];

/// The parts, and what each can have besides.
const PARTS: [(&str, &[&str]); 11] = [
    ("picture", &["mesh", "size", "lies"]),
    ("text", &["text", "size", "align", "rim", "single", "frame"]),
    (
        "button",
        &[
            "text", "size", "align", "rim", "single", "style", "press", "turn", "on", "over",
            "off", "drag", "reads",
        ],
    ),
    ("slider", &["change", "least", "most", "step"]),
    ("number", &["change", "least", "most"]),
    ("check", &["change"]),
    ("input", &["write", "most", "secret", "style"]),
    ("choice", &["change", "items"]),
    ("list", &["change", "items"]),
    (
        "box",
        &["size", "scroll", "bar", "flow", "columns", "step", "each", "lines", "below", "frame"],
    ),
    (
        "view",
        &[
            "size", "person", "from", "toward", "fov", "sun", "shines", "ambient", "action",
            "without", "tableau", "value", "item", "modifier",
        ],
    ),
];

/// A file of a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    table: Table,
    /// The state that it begins with.
    start: Data,
}

/// Where a part gets what it shows from: the line of a box, and then whatever the screen is given. The first that
/// has a name counts.
#[derive(Default)]
pub(crate) struct Given<'a> {
    line: Option<(usize, &'a Data)>,
    screen: &'a [&'a Data],
}

impl Given<'_> {
    fn get(&self, name: &str) -> Option<&Datum> {
        let line = self.line.map(|(_, line)| line).into_iter();
        line.chain(self.screen.iter().copied()).find_map(|data| data.get(name))
    }
}

type Answer<T> = Result<T, Problem>;

/// Letters of a name in braces.
const LONGEST_NAME: usize = 400;

/// What stands between the first brace of a text and the one that belongs to it, and what comes behind.
fn braced(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0;
    // Names are short, and a text full of braces is not looked through again and again.
    for (at, letter) in text.char_indices().take(LONGEST_NAME) {
        match letter {
            '{' => depth += 1,
            '}' if depth == 1 => return Some((&text[1..at], &text[at + 1..])),
            '}' => depth -= 1,
            _ if depth == 0 => return None,
            _ => {}
        }
    }
    None
}

/// The name in `{name}` with nothing around it. It can have others in it, such as `{size_of_{thing}}`.
fn alone(text: &str, given: &Given) -> Option<String> {
    let (name, rest) = braced(text)?;
    (!name.is_empty() && rest.is_empty()).then(|| filled(name, given))
}

/// Puts what is given into a text, in place of each `{name}`. What is not given leaves nothing.
fn filled(text: &str, given: &Given) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        let Some((name, after)) = braced(&rest[at..]) else {
            out.push('{');
            rest = &rest[at + 1..];
            continue;
        };
        // One within another is filled in first. There are at most as many as the text has letters.
        let name = if name.contains('{') { filled(name, given) } else { name.to_owned() };
        match given.get(&name) {
            Some(Datum::Text(text)) => out.push_str(text),
            Some(Datum::Number(number)) => out.push_str(&number.to_string()),
            Some(Datum::Lines(_)) | None => {}
        }
        rest = after;
    }
    out + rest
}

/// Works out numbers such as `({width} or 0.65) * 1000 - 5`.
struct Sum<'a> {
    rest: &'a str,
    given: &'a Given<'a>,
    depth: usize,
}

/// Parentheses within each other, and braces.
const MOST_DEPTH: usize = 50;

/// A number, or None if something in it is to be given and is not. The error is that it is no sum.
type Worked = Result<Option<f64>, ()>;

impl<'a> Sum<'a> {
    fn takes(&mut self, sign: &str) -> bool {
        self.rest = self.rest.trim_start();
        let rest = self.rest.strip_prefix(sign);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    /// Behind `or` stands what counts if something before it is not given.
    fn whole(&mut self) -> Worked {
        self.depth += 1;
        if self.depth > MOST_DEPTH {
            return Err(());
        }
        let mut value = self.terms()?;
        while self.takes("or ") {
            let other = self.terms()?;
            value = value.or(other);
        }
        self.depth -= 1;
        Ok(value)
    }

    fn terms(&mut self) -> Worked {
        let mut value = self.factors()?;
        loop {
            let sign = if self.takes("+") {
                1.0
            } else if self.takes("-") {
                -1.0
            } else {
                return Ok(value);
            };
            let next = self.factors()?;
            value = value.zip(next).map(|(a, b)| a + sign * b);
        }
    }

    fn factors(&mut self) -> Worked {
        let mut value = self.one()?;
        loop {
            let divides = if self.takes("*") {
                false
            } else if self.takes("/") {
                true
            } else {
                return Ok(value);
            };
            let next = self.one()?;
            value = value.zip(next).map(|(a, b)| if divides { a / b } else { a * b });
        }
    }

    fn one(&mut self) -> Worked {
        if self.takes("(") {
            let value = self.whole()?;
            return if self.takes(")") { Ok(value) } else { Err(()) };
        }
        if self.takes("-") {
            self.depth += 1;
            if self.depth > MOST_DEPTH {
                return Err(());
            }
            let value = self.one()?;
            self.depth -= 1;
            return Ok(value.map(|value| -value));
        }
        if self.rest.starts_with('{') {
            let (name, rest) = braced(self.rest).ok_or(())?;
            self.rest = rest;
            return Ok(match self.given.get(&filled(name, self.given)) {
                Some(Datum::Number(number)) => Some(*number),
                _ => None,
            });
        }
        let end = self.rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '.');
        let (word, rest) = self.rest.split_at(end.unwrap_or(self.rest.len()));
        self.rest = rest;
        match word.strip_prefix("0x") {
            Some(digits) => u32::from_str_radix(digits, 16).map(f64::from).map_err(drop),
            None => word.parse().map_err(drop),
        }
        .map(Some)
    }
}

fn worked_out(text: &str, given: &Given) -> Worked {
    let mut sum = Sum { rest: text, given, depth: 0 };
    let value = sum.whole()?;
    // What cannot be worked out, such as something divided by nothing, is not there.
    if sum.rest.trim().is_empty() { Ok(value.filter(|value| value.is_finite())) } else { Err(()) }
}

pub(crate) fn wrong(value: &Value, name: &str, en: &str, zh: &str) -> Problem {
    let what = value.what();
    Problem::new(
        value.line,
        say!("`{name}` has to be {en}, and is {what}", "`{name}` 要写{zh}，这里是{what}"),
    )
}

/// A number, or nothing if it is to be given and is not.
pub(crate) fn number(value: &Value, name: &str, given: &Given) -> Answer<Option<f64>> {
    match &value.kind {
        Is::Number(number) => Ok(Some(*number)),
        Is::Text(text) => {
            worked_out(text, given).map_err(|()| wrong(value, name, "a number", "数"))
        }
        _ => Err(wrong(value, name, "a number", "数字")),
    }
}

/// Two numbers, or one for both.
pub(crate) fn pair(value: &Value, name: &str, given: &Given) -> Answer<Option<Place>> {
    if let Is::Table(table) = &value.kind {
        let [x, y] = &table.listed[..] else {
            return Err(wrong(value, name, "two numbers", "两个数"));
        };
        let both = [number(x, name, given)?, number(y, name, given)?];
        return Ok(both[0].zip(both[1]).map(|(x, y)| [x as f32, y as f32]));
    }
    Ok(number(value, name, given)?.map(|number| [number as f32; 2]))
}

/// `0xRRGGBB`, or red, green and blue from 0 to 1.
pub(crate) fn colour(value: &Value, name: &str, given: &Given) -> Answer<Option<Color>> {
    if let Is::Table(table) = &value.kind {
        let mut color = [0.0, 0.0, 0.0, 1.0];
        if table.listed.len() != 3 {
            return Err(wrong(value, name, "three numbers", "三个数"));
        }
        for (place, value) in color.iter_mut().zip(&table.listed) {
            *place = number(value, name, given)?.unwrap_or(0.0) as f32;
        }
        return Ok(Some(color));
    }
    Ok(number(value, name, given)?.map(|number| {
        let [_, r, g, b] = (number as u32).to_be_bytes();
        [r, g, b, 255].map(|n| f32::from(n) / 255.0)
    }))
}

pub(crate) fn truth(table: &Table, name: &str) -> Answer<bool> {
    match table.get(name) {
        None => Ok(false),
        Some(Value { kind: Is::Truth(truth), .. }) => Ok(*truth),
        Some(value) => Err(wrong(value, name, "true or false", " true 或 false")),
    }
}

/// A text: as it stands, or as a table with a name in the language files, and what it is in some languages.
fn text(value: &Value, name: &str, given: &Given, speech: &Speech) -> Answer<String> {
    match &value.kind {
        Is::Text(text) => Ok(spaced(&filled(text, given))),
        Is::Number(number) => Ok(number.to_string()),
        Is::Table(table) => {
            let get = |name: &str| match table.get(name).map(|value| &value.kind) {
                Some(Is::Text(text)) => Some(text.as_str()),
                _ => None,
            };
            // What stands in place of `%d` and `%s`, in their order.
            let put = table.listed.iter().map(|value| match &value.kind {
                Is::Text(text) => Ok(filled(text, given)),
                Is::Number(number) => Ok(number.to_string()),
                _ => Err(wrong(value, name, "a text", "文字")),
            });
            let put = put.collect::<Answer<Vec<_>>>()?;
            if let Some(text) = get("name").and_then(|name| (speech.words)(name)) {
                return Ok(put_in(&text, &put));
            }
            let family = if speech.language.starts_with("cn") { "zh" } else { "en" };
            let own = get(speech.language).or_else(|| get(family)).or_else(|| get("en"));
            let any = own.or_else(|| {
                table.named.iter().find_map(|(name, _)| get(name).filter(|_| name != "name"))
            });
            let any = any.or_else(|| get("name"));
            any.map(|text| spaced(&put_in(&filled(text, given), &put))).ok_or_else(|| {
                wrong(
                    value,
                    name,
                    "a text, or a table such as { en = \"…\" }",
                    "文字，或者 { zh = \"…\" } 这样的表",
                )
            })
        }
        _ => Err(wrong(value, name, "a text", "文字")),
    }
}

/// The texts of the game have `%d`, `%s` and the like where something is put in, and `%%` for the sign itself.
pub fn put_in(text: &str, values: &[String]) -> String {
    if values.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let (mut letters, mut values) = (text.chars(), values.iter());
    while let Some(letter) = letters.next() {
        // Some say how many digits they want, such as `%2.1f`.
        let mut after = letters.clone();
        let kind = after.find(|own| !own.is_ascii_digit() && *own != '.');
        match (letter, letters.clone().next(), kind) {
            ('%', Some('%'), _) => {
                letters.next();
                out.push('%');
            }
            ('%', _, Some('d' | 's' | 'f' | 'c')) => {
                letters = after;
                out.extend(values.next().map(String::as_str));
            }
            _ => out.push(letter),
        }
    }
    out
}

/// A text with a space behind every Chinese letter, as those of the game have it. Without them, the letters of its
/// font lie over each other.
fn spaced(text: &str) -> String {
    let is_wide = |letter: char| {
        matches!(letter, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}')
            || matches!(letter, '—' | '…' | '“' | '”' | '‘' | '’')
    };
    let mut all = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        all.push(letter);
        if is_wide(letter) && letters.peek().is_some_and(|next| *next != ' ') {
            all.push(' ');
        }
    }
    all
}

/// How a text lies, from words such as `top center`.
fn flags(table: &Table) -> Answer<Flags> {
    let mut flags = 0;
    if let Some(value) = table.get("align") {
        let Is::Text(text) = &value.kind else {
            return Err(wrong(value, "align", "a text", "文字"));
        };
        const WORDS: [(&str, u32); 4] = [
            ("left", Flags::LEFT.0),
            ("center", Flags::CENTER.0),
            ("right", Flags::RIGHT.0),
            ("top", Flags::HANGS.0),
        ];
        for word in text.split_whitespace() {
            let Some((_, flag)) = WORDS.iter().find(|(known, _)| *known == word) else {
                let word = short(word);
                let what = say!("`align` knows no `{word}`", "`align` 里不能写 `{word}`");
                let hint = meant(&word, WORDS.map(|(known, _)| known));
                return Err(Problem::new(value.line, what).hint(hint));
            };
            flags |= flag;
        }
    }
    for (name, flag) in [("rim", Flags::RIM), ("single", Flags::SINGLE_LINE)] {
        if truth(table, name)? {
            flags |= flag.0;
        }
    }
    Ok(Flags(flags))
}

/// Which part a table is, and what can stand in it.
pub(crate) fn kind_of<'v>(
    value: &'v Value,
    common: &'static [&'static str],
    parts: &[(&'static str, &'static [&'static str])],
) -> Answer<(&'v Table, &'static str)> {
    let Is::Table(table) = &value.kind else {
        return Err(wrong(value, "return { … }", "made of parts", "部件的表"));
    };
    let Some(Value { kind: Is::Text(kind), line, .. }) = table.listed.first() else {
        let what = say!(
            "a part begins with what it is, such as {{ \"text\", … }}",
            "部件的第一项要写它是什么，例如 {{ \"text\", … }}"
        );
        return Err(Problem::new(value.line, what));
    };
    let Some((kind, own)) = parts.iter().find(|(known, _)| known == kind) else {
        let kind = short(kind);
        let what = say!("there is no part `{kind}`", "没有 `{kind}` 这种部件");
        return Err(
            Problem::new(*line, what).hint(meant(&kind, parts.iter().map(|(known, _)| *known)))
        );
    };
    let names = || common.iter().chain(*own).copied();
    if let Some((name, value)) = table.named.iter().find(|(name, _)| !names().any(|n| n == name)) {
        let name = short(name);
        let what = say!("`{kind}` has no `{name}`", "`{kind}` 没有 `{name}`");
        return Err(Problem::new(value.line, what).hint(meant(&name, names())));
    }
    Ok((table, kind))
}

/// How the parts of a box follow each other: down, or in rows of so many.
struct Flow {
    columns: usize,
    step: Place,
    /// The last line lies at the foot of the box, and the others above it.
    up: bool,
}

impl Flow {
    fn read(table: &Table, given: &Given) -> Answer<Self> {
        let (grid, up) = match table.get("flow") {
            None => (false, false),
            Some(value) => match &value.kind {
                Is::Text(flow) if flow == "down" => (false, false),
                Is::Text(flow) if flow == "up" => (false, true),
                Is::Text(flow) if flow == "grid" => (true, false),
                _ => {
                    return Err(wrong(
                        value,
                        "flow",
                        "\"down\", \"up\" or \"grid\"",
                        " \"down\"、\"up\" 或 \"grid\"",
                    ));
                }
            },
        };
        let step = table.get("step").map(|v| pair(v, "step", given)).transpose()?.flatten();
        let columns = table.get("columns").map(|v| number(v, "columns", given)).transpose()?;
        let columns = columns.flatten().map_or(1, |columns| columns.clamp(1.0, 1000.0) as usize);
        Ok(Self { columns: if grid { columns } else { 1 }, step: step.unwrap_or_default(), up })
    }

    /// Where one of them is, from the upper left corner.
    fn place(&self, [left, top]: Place, number: usize) -> Place {
        let (row, column) = (number / self.columns, number % self.columns);
        [left + self.step[0] * column as f32, top - self.step[1] * (row + 1) as f32]
    }
}

struct Making<'a> {
    screen: Screen,
    speech: &'a Speech<'a>,
    /// Parts are made whatever their `when` says.
    all: bool,
    /// The numbers of the parts that have names.
    names: BTreeMap<String, i64>,
    /// What the parts of a box make room for.
    below: Option<Below>,
}

/// Some names with what they are to have, such as `{ page = "battle" }`.
fn state(table: &Table, name: &str, given: &Given) -> Answer<Option<Data>> {
    let Some(value) = table.get(name) else { return Ok(None) };
    let Is::Table(names) = &value.kind else {
        return Err(wrong(value, name, "a table", "表"));
    };
    let datum = |(name, value): &(String, Value)| match &value.kind {
        Is::Number(number) => Ok((name.clone(), Datum::Number(*number))),
        Is::Text(text) => Ok((name.clone(), Datum::Text(filled(text, given)))),
        _ => Err(wrong(value, name, "a number or a text", "数或文字")),
    };
    names.named.iter().map(datum).collect::<Answer<_>>().map(Some)
}

/// Whether what is given is as a state says.
fn fits(state: &Data, given: &Given) -> bool {
    state.iter().all(|(name, wanted)| given.get(name) == Some(wanted))
}

impl Making<'_> {
    /// Makes a part. `at` is where the place counts from, and `inside` the box that cuts it off.
    fn part(&mut self, value: &Value, given: &Given, from: Place, inside: i64) -> Answer<()> {
        let (table, kind) = kind_of(value, &COMMON, &PARTS)?;
        let get = |name: &str| table.get(name);
        if let Some(when) = state(table, "when", given)?
            && !self.all
            && !fits(&when, given)
        {
            return Ok(());
        }
        let own = match get("name") {
            None => None,
            Some(Value { kind: Is::Text(name), .. }) => given.get(name),
            Some(value) => return Err(wrong(value, "name", "a text", "文字")),
        };
        let at = get("at").map(|v| pair(v, "at", given)).transpose()?.flatten().unwrap_or_default();
        let mut at = [from[0] + at[0], from[1] + at[1]];
        let mut inside = inside;
        let framed = matches!(kind, "box" | "text") && truth(table, "frame")?;
        let follows = truth(table, "follows")?;
        if framed {
            let made = self.screen.create(Kind::Plate, "");
            let made = made.map_err(|why| Problem::new(value.line, why))?;
            self.screen.put_into(made, inside);
            if let Some(part) = self.screen.part_mut(made) {
                part.set(Aim::At(at));
                part.follows = follows;
            }
            (at, inside) = ([0.0; 2], made);
        }
        let size = get("size").map(|v| pair(v, "size", given)).transpose()?.flatten();
        if kind == "box" {
            return self.lines(
                value.line,
                table,
                given,
                own,
                [at, size.unwrap_or_default()],
                inside,
            );
        }
        let written = match (own, get("text")) {
            (Some(Datum::Text(text)), _) if kind != "picture" => text.clone(),
            (Some(Datum::Number(number)), _) if kind != "picture" => number.to_string(),
            (_, Some(value)) => text(value, "text", given, self.speech)?,
            _ => String::new(),
        };
        let write = get("write").map(|value| match &value.kind {
            Is::Text(name) => Ok(filled(name, given)),
            _ => Err(wrong(value, "write", "a name", "名称")),
        });
        let write = write.transpose()?;
        let tableau = get("tableau").map(|v| number(v, "tableau", given)).transpose()?;
        let view = match kind {
            "view" if tableau.is_none() => {
                let Some(view) = view(table, given, own, size)? else { return Ok(()) };
                Some(Arc::new(view))
            }
            _ => None,
        };
        let (kind, written) = match kind {
            "view" => match tableau {
                Some(Some(tableau)) => {
                    let value = get("value").map(|v| number(v, "value", given)).transpose()?;
                    let value = value.flatten().unwrap_or(0.0) as i64;
                    (Kind::Tableau { mesh: -1, tableau: tableau as i64, value }, String::new())
                }
                // Nobody has given one.
                Some(None) => return Ok(()),
                None => (Kind::View, String::new()),
            },
            "picture" => match mesh(value, table, given, own)? {
                Some(made) => made,
                None => return Ok(()),
            },
            "text" => (Kind::Text(flags(table)?), written),
            "slider" => (Kind::Slider, String::new()),
            "number" => (Kind::WideNumber, String::new()),
            "check" => (Kind::Check, String::new()),
            "input" => {
                let write = write.as_deref().ok_or_else(|| {
                    Problem::new(value.line, say!("`input` needs `write`", "`input` 要写 `write`"))
                })?;
                let now = match given.get(write) {
                    Some(Datum::Text(text)) => text.clone(),
                    Some(Datum::Number(number)) => number.to_string(),
                    _ => String::new(),
                };
                let kind = match get("style").map(|value| &value.kind) {
                    None => Kind::SimpleTextBox,
                    Some(Is::Text(style)) if style == "plate" => Kind::TextBox,
                    _ => {
                        let value = get("style").unwrap_or(value);
                        return Err(wrong(value, "style", "\"plate\"", " \"plate\""));
                    }
                };
                (kind, now)
            }
            "choice" => (Kind::ComboLabel, String::new()),
            "list" => (Kind::Combo, String::new()),
            _ => (style(table)?.map_or_else(|| flags(table).map(Kind::Button), Ok)?, written),
        };
        let change = get("change").map(|value| match &value.kind {
            Is::Text(name) => Ok(filled(name, given)),
            _ => Err(wrong(value, "change", "a name", "名称")),
        });
        let change = change.transpose()?;
        let value_now = change.as_deref().map(|name| match given.get(name) {
            Some(Datum::Number(number)) => Some(*number),
            _ => None,
        });
        let turn = state(table, "turn", given)?;
        let on = state(table, "on", given)?.is_some_and(|on| fits(&on, given));
        let color = |name: &str| -> Answer<Option<Color>> {
            get(name).map_or(Ok(None), |value| colour(value, name, given))
        };
        let press = match get("press") {
            Some(value) => text(value, "press", given, self.speech)?,
            None => String::new(),
        };
        let is_button = get("press").is_some() || get("turn").is_some() || get("style").is_some();
        let is_button = (is_button || matches!(kind, Kind::Button(_))) && !kind.is_typed();
        let off = value_now == Some(None)
            || is_button && (turn.is_none() || !press.is_empty()) && !(self.speech.taken)(&press);
        let (usual, off_color) = (color("colour")?, color("off")?);
        let over = color("over")?;
        let end = |name: &str| -> Answer<Option<f64>> {
            get(name).map_or(Ok(None), |value| number(value, name, given))
        };
        let (least, most) = (end("least")?, end("most")?);
        let step = match kind {
            Kind::Slider => end("step")?.filter(|step| *step > 0.0).unwrap_or(1.0),
            _ => 1.0,
        };
        let alpha = get("alpha").map(|v| number(v, "alpha", given)).transpose()?.flatten();
        let scale = get("scale").map(|v| pair(v, "scale", given)).transpose()?.flatten();
        let lies = get("lies").map(|v| pair(v, "lies", given)).transpose()?.flatten();
        let tooltip = get("tooltip").map(|v| text(v, "tooltip", given, self.speech)).transpose()?;
        let reads = get("reads").map(|v| text(v, "reads", given, self.speech)).transpose()?;

        let made = self.screen.create(kind, &written);
        let made = made.map_err(|why| Problem::new(value.line, why))?;
        self.screen.put_into(made, inside);
        for item in self.items(get("items"), given)? {
            self.screen.add_item(made, &item).map_err(|why| Problem::new(value.line, why))?;
        }
        if let Some(tooltip) = tooltip {
            self.screen.set_tooltip(made, &tooltip).map_err(|why| Problem::new(value.line, why))?;
        }
        if let Some(part) = self.screen.part_mut(made) {
            part.set(Aim::At(at));
            part.set(Aim::Scale(scale.unwrap_or([1.0; 2])));
            part.set(Aim::Alpha(alpha.unwrap_or(1.0) as f32));
            part.size = size;
            if matches!(kind, Kind::Mesh(_) | Kind::Named) {
                (part.size, part.fit) = (None, size);
                part.turn = lies.map(|lies| lying(lies, at));
            }
            if view.is_some() {
                // The picture of a view is 100 units wide and high.
                part.set(Aim::Scale(size.unwrap_or([100.0; 2]).map(|length| length / 100.0)));
                (part.size, part.view) = (None, view);
            }
            part.color = if off { off_color.or(usual) } else { usual };
            part.hover = over;
            part.below = self.below;
            part.enabled = !off;
            part.secret = truth(table, "secret")?;
            part.drags = truth(table, "drag")?;
            part.follows = follows && !framed;
            if kind.is_typed() {
                part.longest = most.map(|most| most.clamp(0.0, 1e6) as usize);
            } else if let (Some(least), Some(most)) = (least, most) {
                part.set_limits(least, most);
                part.step = step;
            }
            part.value = value_now.flatten().unwrap_or(if on { 1.0 } else { 0.0 });
        }
        if let Some(Value { kind: Is::Text(name), .. }) = get("name") {
            self.names.insert(name.clone(), made);
        }
        if let Some(write) = write {
            self.screen.writes.insert(made, write);
        }
        if let Some(reads) = reads {
            self.screen.reads.insert(made, reads);
        }
        if let Some(turn) = turn {
            self.screen.turns.insert(made, turn);
        }
        let name = change.unwrap_or(press);
        if !name.is_empty() {
            let line = given.line.map(|(line, _)| line);
            self.screen.presses.insert(made, Press { name, line, value: 0.0 });
        }
        Ok(())
    }

    /// The texts of what can be chosen.
    fn items(&self, value: Option<&Value>, given: &Given) -> Answer<Vec<String>> {
        let Some(value) = value else { return Ok(vec![]) };
        let Is::Table(items) = &value.kind else {
            return Err(wrong(value, "items", "a table", "表"));
        };
        let own = items.listed.iter().map(|item| text(item, "items", given, self.speech));
        let mut all = own.collect::<Answer<Vec<_>>>()?;
        // One for each line that the screen is given under this name.
        let lines = match items.get("each").map(|each| &each.kind) {
            Some(Is::Text(name)) => given.get(name),
            _ => None,
        };
        if let Some(Datum::Lines(lines)) = lines {
            all.extend(lines.iter().filter_map(|line| match line.get("text")? {
                Datum::Text(text) => Some(spaced(text)),
                _ => None,
            }));
        }
        Ok(all)
    }

    /// Makes what lies in a box: its own parts, and one for each line that it is given or has.
    fn lines(
        &mut self,
        line: u32,
        table: &Table,
        given: &Given,
        own: Option<&Datum>,
        [at, size]: [Place; 2],
        inside: i64,
    ) -> Answer<()> {
        let (mut from, mut inside) = (at, inside);
        let scrolls = truth(table, "scroll")?;
        if scrolls {
            let text = Kind::Text(Flags::SCROLLS);
            let made = self.screen.create(text, "").map_err(|why| Problem::new(line, why))?;
            self.screen.put_into(made, inside);
            let bar = table.get("bar").map(|v| number(v, "bar", given)).transpose()?.flatten();
            if let Some(part) = self.screen.part_mut(made) {
                part.set(Aim::At(at));
                part.size = Some(size);
                part.bar = bar.unwrap_or(1.0) as f32;
            }
            (from, inside) = ([0.0; 2], made);
        }
        let flow = Flow::read(table, given)?;
        let each = table.get("each");
        if each.is_none() && flow.step[1] > 0.0 {
            // They hang from the upper edge, one after the other. Those that are not there leave no room.
            let shown = |value: &&Value| {
                let Is::Table(part) = &value.kind else { return Ok(true) };
                Ok(self.all || state(part, "when", given)?.is_none_or(|when| fits(&when, given)))
            };
            let mut parts = vec![];
            for value in &table.listed[1..] {
                if shown(&value)? {
                    parts.push(value);
                }
            }
            // As with lines, the last one stays in the box if there are too many.
            let rows = parts.len().div_ceil(flow.columns);
            let high = flow.step[1] * rows as f32;
            let top = from[1] + size[1].max(high);
            if scrolls
                && high > 0.0
                && let Some(part) = self.screen.part_mut(inside)
            {
                part.rows = Some(high);
            }
            for (number, value) in parts.into_iter().enumerate() {
                let place = flow.place([from[0], top], number);
                self.part(value, given, place, inside)?;
            }
        } else {
            for value in &table.listed[1..] {
                self.part(value, given, from, inside)?;
            }
        }
        let Some(each) = each else { return Ok(()) };
        let written;
        let lines = match (own, table.get("lines")) {
            (Some(Datum::Lines(lines)), _) => lines,
            (_, Some(value)) => {
                written = self.written(value, given)?;
                &written
            }
            _ => return Ok(()),
        };
        // They hang from the upper edge. Those that have no room begin higher.
        let rows = lines.len().div_ceil(flow.columns);
        let high = flow.step[1] * rows as f32;
        let top = from[1] + if flow.up { high } else { size[1].max(high) };
        if scrolls
            && high > 0.0
            && let Some(part) = self.screen.part_mut(inside)
        {
            part.rows = Some(high);
        }
        if let Some(value) = table.get("below") {
            let Is::Text(name) = &value.kind else {
                return Err(wrong(value, "below", "the name of a text", "文字部件的名称"));
            };
            // One that is not there now, or stands behind the box, needs no room.
            let most = (size[1] - flow.step[1] * rows as f32).max(0.0);
            self.below = self.names.get(name).map(|part| Below { part: *part, top, most });
        }
        let made = lines.iter().enumerate().try_for_each(|(number, line)| {
            let given = Given { line: Some((number, line)), screen: given.screen };
            self.part(each, &given, flow.place([from[0], top], number), inside)
        });
        self.below = None;
        made
    }

    /// The lines that a file has for a box.
    fn written(&self, value: &Value, given: &Given) -> Answer<Vec<Data>> {
        let Is::Table(table) = &value.kind else {
            return Err(wrong(value, "lines", "a table", "表"));
        };
        let line = |value: &Value| -> Answer<Data> {
            let Is::Table(table) = &value.kind else {
                return Err(wrong(value, "lines", "made of tables", "由表组成的表"));
            };
            let datum = |(name, value): &(String, Value)| {
                let datum = match &value.kind {
                    Is::Number(number) => Datum::Number(*number),
                    _ => Datum::Text(text(value, name, given, self.speech)?),
                };
                Ok((name.clone(), datum))
            };
            table.named.iter().map(datum).collect()
        };
        table.listed.iter().map(line).collect()
    }
}

/// Three numbers.
fn three(table: &Table, name: &str, given: &Given, usual: [f32; 3]) -> Answer<[f32; 3]> {
    let Some(value) = table.get(name) else { return Ok(usual) };
    let Is::Table(numbers) = &value.kind else {
        return Err(wrong(value, name, "three numbers", "三个数"));
    };
    if numbers.listed.len() != 3 {
        return Err(wrong(value, name, "three numbers", "三个数"));
    }
    let mut three = usual;
    for (place, value) in three.iter_mut().zip(&numbers.listed) {
        *place = number(value, name, given)?.map_or(*place, |number| number as f32);
    }
    Ok(three)
}

/// Somebody seen by a camera. None if nobody has been given.
fn view(
    table: &Table,
    given: &Given,
    own: Option<&Datum>,
    size: Option<Place>,
) -> Answer<Option<View>> {
    let one = |name: &str, usual: f32| -> Answer<f32> {
        let number = table.get(name).map(|value| number(value, name, given)).transpose()?;
        Ok(number.flatten().map_or(usual, |number| number as f32))
    };
    let person = match own {
        Some(Datum::Number(person)) => Some(*person),
        _ => table.get("person").map(|v| number(v, "person", given)).transpose()?.flatten(),
    };
    let from = three(table, "from", given, [0.0, 2.0, 1.6])?;
    let toward = three(table, "toward", given, [0.0, -1.0, 0.0])?;
    let fov = one("fov", 30.0)?.clamp(1.0, 170.0).to_radians();
    let [wide, high] = size.unwrap_or([100.0; 2]).map(|length| length.abs().max(1.0));
    const NEAR: f32 = 0.1;
    let sees = 2.0 * NEAR * (fov / 2.0).tan();
    let stand = |at, axes| Stand { at, axes };
    // It looks down its own Z, and Y is up in the picture.
    let back = unit(toward.map(|part| -part));
    let right = unit(cross([0.0, 0.0, 1.0], back));
    let lens = Lens {
        stand: stand(from, [right, cross(back, right), back]),
        perspective: true,
        sees: [sees * wide / high, sees],
        near: NEAR,
        far: 100.0,
    };
    let shines = unit(three(table, "shines", given, [0.4, -0.5, -0.75])?);
    let sun = Lamp {
        stand: stand([0.0; 3], [[1.0, 0.0, 0.0], shines, [0.0, 0.0, 1.0]]),
        color: three(table, "sun", given, [1.75, 1.5, 1.25])?,
        sun: true,
    };
    let ambient = three(table, "ambient", given, [0.1, 0.11, 0.15])?;
    const PLACES: [(&str, i64); 8] = [
        ("weapons", 0xf),
        ("head", 0x10),
        ("body", 0x20),
        ("feet", 0x40),
        ("hands", 0x80),
        ("horse", 0x100),
        ("full_helmet", 0x200),
        ("nothing", 0),
    ];
    let mut left_out = 0;
    if let Some(value) = table.get("without") {
        let Is::Text(text) = &value.kind else {
            return Err(wrong(value, "without", "a text", "文字"));
        };
        for word in text.split_whitespace() {
            let Some((_, flags)) = PLACES.iter().find(|(known, _)| *known == word) else {
                let word = short(word);
                let what = say!("`without` knows no `{word}`", "`without` 里不能写 `{word}`");
                let hint = meant(&word, PLACES.map(|(known, _)| known));
                return Err(Problem::new(value.line, what).hint(hint));
            };
            left_out |= flags;
        }
    }
    let action = match table.get("action") {
        None => "stand_man".to_owned(),
        Some(Value { kind: Is::Text(name), .. }) => filled(name, given),
        Some(value) => return Err(wrong(value, "action", "a text", "文字")),
    };
    let whole = |name: &str| -> Answer<Option<i64>> {
        let number = table.get(name).map(|value| number(value, name, given)).transpose()?;
        Ok(number.flatten().map(|number| number as i64))
    };
    let view = |person, item| View { person, item, lens, ambient, sun, action, left_out };
    if table.get("item").is_some() {
        // A place without anything has a number below 0, or none.
        let item = whole("item")?.filter(|item| *item >= 0);
        let modifier = whole("modifier")?.unwrap_or(0);
        return Ok(item.map(|item| view(-1, Some([item, modifier]))));
    }
    Ok(person.map(|person| view(person as i64, None)))
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The same way, one long. One without a length points up.
fn unit(way: [f32; 3]) -> [f32; 3] {
    let length = way.iter().map(|part| part * part).sum::<f32>().sqrt();
    if length > 1e-6 && length.is_finite() {
        way.map(|part| part / length)
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// The mesh of a picture: a name in the files, or a number of the module. None if it is to be given and is not.
fn mesh(
    value: &Value,
    table: &Table,
    given: &Given,
    own: Option<&Datum>,
) -> Answer<Option<(Kind, String)>> {
    let of = |datum: &Datum| match datum {
        Datum::Number(number) => Some((Kind::Mesh(*number as i64), String::new())),
        Datum::Text(name) => Some((Kind::Named, name.clone())),
        Datum::Lines(_) => None,
    };
    if let Some(made) = own.and_then(of) {
        return Ok(Some(made));
    }
    let Some(mesh) = table.get("mesh") else {
        return Err(Problem::new(
            value.line,
            say!("`picture` needs `mesh`", "`picture` 要写 `mesh`"),
        ));
    };
    match &mesh.kind {
        Is::Text(name) => match alone(name, given) {
            Some(name) => Ok(given.get(&name).and_then(of)),
            None => Ok(Some((Kind::Named, filled(name, given)))),
        },
        Is::Number(number) => Ok(Some((Kind::Mesh(*number as i64), String::new()))),
        _ => Err(wrong(mesh, "mesh", "the name of a mesh", "网格的名称")),
    }
}

/// Where the sides of a mesh point to that lies on the ground, for a view that is so many degrees to the left of north
/// and looks down by so many. It sees 40 degrees from the lower to the upper edge of the screen, and the mesh is
/// somewhere on that.
fn lying([heading, tilt]: Place, at: Place) -> [[f32; 3]; 3] {
    let ((turn, ahead), (down, level)) =
        (heading.to_radians().sin_cos(), tilt.to_radians().sin_cos());
    let half = 20f32.to_radians().tan();
    // How far it is from the middle of the picture, one unit away from the eye
    let [across, up] = [(at[0] - 500.0) / 375.0 * half, (at[1] - 375.0) / 375.0 * half];
    // To the right, towards the upper edge and towards the eye
    let sides = [
        [ahead, -turn * down, turn * level],
        [turn, ahead * down, -ahead * level],
        [0.0, level, down],
    ];
    sides.map(|[x, y, near]| [x + across * near, y + up * near, near])
}

/// The frame of a button, if it has one.
fn style(table: &Table) -> Answer<Option<Kind>> {
    const STYLES: [(&str, Kind); 14] = [
        ("medium", Kind::Styled("medium")),
        ("long", Kind::Styled("long")),
        ("short", Kind::Styled("short")),
        ("page_tab", Kind::Styled("page_tab")),
        ("game", Kind::GameButton),
        ("in_game", Kind::InGameButton),
        ("answer", Kind::Answer),
        ("tab", Kind::Styled("tab")),
        ("saved_game", Kind::Styled("saved_game")),
        ("plus", Kind::Styled("plus")),
        ("member", Kind::Styled("member")),
        ("slot", Kind::Styled("slot")),
        ("worn", Kind::Styled("worn")),
        ("map", Kind::Styled("map_button")),
    ];
    let Some(value) = table.get("style") else { return Ok(None) };
    let Is::Text(name) = &value.kind else {
        return Err(wrong(value, "style", "a text", "文字"));
    };
    let style = STYLES.iter().find(|(known, _)| known == name).map(|(_, kind)| *kind);
    style.map(Some).ok_or_else(|| {
        let name = short(name);
        let what = say!("there is no style `{name}`", "没有 `{name}` 这种样式");
        Problem::new(value.line, what).hint(meant(&name, STYLES.map(|(known, _)| known)))
    })
}

impl Page {
    /// Reads a file. A mistake in it says on which line it is.
    pub fn read(text: &str) -> Answer<Self> {
        let mut page = Self { table: parse(text)?, start: Data::new() };
        page.check()?;
        Ok(page)
    }

    /// Makes it once with nothing to show, and each of its lines once, so that mistakes come out at once.
    fn check(&mut self) -> Answer<()> {
        self.start = state(&self.table, "start", &Given::default())?.unwrap_or_default();
        fn names(value: &Value, into: &mut Data) {
            let Is::Table(table) = &value.kind else { return };
            if let (Some(Is::Text(name)), Some(_), None) =
                (table.get("name").map(|v| &v.kind), table.get("each"), table.get("lines"))
            {
                into.insert(name.clone(), Datum::Lines(vec![Data::new()]));
            }
            table.listed.iter().for_each(|value| names(value, into));
        }
        let mut data = Data::new();
        self.table.listed.iter().for_each(|value| names(value, &mut data));
        let speech = Speech { words: &|_| None, language: "en", taken: &|_| true };
        self.made(-1, &[&data], &speech, true).map(|_| ())
    }

    /// The screen with this to show.
    /// The first of `given` that has a name counts.
    pub fn make(&self, number: i64, given: &[&Data], speech: &Speech) -> Answer<Screen> {
        self.made(number, given, speech, false)
    }

    fn made(&self, number: i64, given: &[&Data], speech: &Speech, all: bool) -> Answer<Screen> {
        let table = &self.table;
        if let Some((name, value)) = table.named.iter().find(|(n, _)| !WHOLE.contains(&n.as_str()))
        {
            let name = short(name);
            let what = say!("a screen has no `{name}`", "界面没有 `{name}`");
            return Err(Problem::new(value.line, what).hint(meant(&name, WHOLE)));
        }
        let layers: Vec<&Data> = given.iter().copied().chain([&self.start]).collect();
        let given = Given { line: None, screen: &layers };
        // It stays under what is opened later.
        let mut screen = Screen::new(Opened { presentation: number, flags: 2, background: 0 });
        screen.dark = truth(table, "dark")?;
        if let Some(value) = table.get("shape") {
            let shape = crate::page::number(value, "shape", &given)?.map(|shape| shape as f32);
            if shape.is_some_and(|shape| !(0.1..=10.0).contains(&shape)) {
                return Err(wrong(value, "shape", "from 0.1 to 10", " 0.1 到 10"));
            }
            screen.shape = shape;
        }
        if let Some(value) = table.get("press") {
            screen.press = Some(text(value, "press", &given, speech)?);
        }
        let mut making = Making { screen, speech, all, names: BTreeMap::new(), below: None };
        for value in &table.listed {
            making.part(value, &given, [0.0; 2], -1)?;
        }
        Ok(making.screen)
    }

    /// Changes parts by their names, as a file in `changes` says.
    pub fn change(&mut self, text: &str) -> Answer<()> {
        let changes = parse(text)?;
        let mut page = self.clone();
        for (name, value) in changes.named {
            put(&mut page.table, name, value);
        }
        for value in changes.listed {
            let line = value.line;
            let Is::Table(mut change) = value.kind else {
                return Err(wrong(&value, "return { … }", "made of changes", "修改组成的表"));
            };
            let mut new = change.listed.drain(..);
            let first = new.next();
            let place = ["remove", "before", "after"].iter().find_map(|how| {
                let value = change.named.iter().find(|(name, _)| name == how)?.1.clone();
                Some((*how, value))
            });
            let (how, name) = match (place, &first) {
                (Some(place), _) => place,
                (None, Some(name)) => ("set", name.clone()),
                (None, None) => {
                    let what = say!(
                        "a change begins with the name of a part",
                        "修改的第一项要写部件的名称"
                    );
                    return Err(Problem::new(line, what));
                }
            };
            let Is::Text(wanted) = &name.kind else {
                return Err(wrong(&name, how, "the name of a part", "部件的名称"));
            };
            let known = page.names();
            let edit = |parts: &mut Vec<Value>, at: usize| match how {
                "remove" => drop(parts.remove(at)),
                "set" => {
                    if let Is::Table(part) = &mut parts[at].kind {
                        for (name, value) in std::mem::take(&mut change.named) {
                            put(part, name, value);
                        }
                    }
                }
                _ => {
                    let at = if how == "after" { at + 1 } else { at };
                    parts.splice(at..at, first.into_iter().chain(new));
                }
            };
            if !with(&mut page.table.listed, wanted, edit) {
                let wanted = short(wanted);
                let what = say!("no part is named `{wanted}`", "没有名叫 `{wanted}` 的部件");
                let hint = meant(&wanted, known.iter().map(String::as_str));
                return Err(Problem::new(name.line, what).hint(hint));
            }
        }
        page.check()?;
        *self = page;
        Ok(())
    }

    /// The names of all parts.
    fn names(&self) -> Vec<String> {
        fn add(value: &Value, into: &mut Vec<String>) {
            let Is::Table(table) = &value.kind else { return };
            if let Some(Value { kind: Is::Text(name), .. }) = table.get("name") {
                into.push(name.clone());
            }
            table.listed.iter().for_each(|value| add(value, into));
        }
        let mut names = vec![];
        self.table.listed.iter().for_each(|value| add(value, &mut names));
        names
    }
}

fn put(table: &mut Table, name: String, value: Value) {
    match table.named.iter_mut().find(|(known, _)| *known == name) {
        Some((_, place)) => *place = value,
        None => table.named.push((name, value)),
    }
}

/// Does something with the list that has the part of this name, and with its place in it.
fn with(parts: &mut Vec<Value>, name: &str, edit: impl FnOnce(&mut Vec<Value>, usize)) -> bool {
    fn at(parts: &[Value], name: &str) -> Option<Vec<usize>> {
        parts.iter().enumerate().find_map(|(n, value)| {
            let Is::Table(table) = &value.kind else { return None };
            match table.get("name").map(|value| &value.kind) {
                Some(Is::Text(known)) if known == name => Some(vec![n]),
                _ => at(&table.listed, name).map(|mut rest| {
                    rest.insert(0, n);
                    rest
                }),
            }
        })
    }
    let Some(way) = at(parts, name) else { return false };
    let (last, before) = way.split_last().expect("it has the place of the part");
    let mut parts = parts;
    for n in before {
        let Is::Table(table) = &mut parts[*n].kind else { return false };
        parts = &mut table.listed;
    }
    edit(parts, *last);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(page: &Page, data: Data) -> Screen {
        let words = |name: &str| (name == "ui_yes").then(|| "Yes, in the files".to_owned());
        let speech = Speech { words: &words, language: "cns", taken: &|press| press != "nobody" };
        page.make(-1, &[&data], &speech).unwrap()
    }

    fn lines(count: usize) -> Datum {
        Datum::Lines(
            (0..count).map(|n| [("text".to_owned(), Datum::Number(n as f64))].into()).collect(),
        )
    }

    /// The texts of a screen, and how high they are.
    fn texts(screen: &Screen) -> Vec<(&str, f32)> {
        screen.parts().iter().map(|part| (part.text.as_str(), part.at[1])).collect()
    }

    fn wrong(text: &str) -> String {
        Page::read(text).unwrap_err().to_string()
    }

    #[test]
    fn lines_hang_from_the_top_and_begin_higher_when_there_are_too_many() {
        let page = Page::read(
            "return { { \"box\", name = \"all\", at = { 5, 100 }, size = { 0, 60 }, step = 20,\n\
             each = { \"text\", text = \"<{text}>\", at = { 1, 2 } } } }",
        );
        let shown = |count| {
            let screen = made(&page.clone().unwrap(), [("all".to_owned(), lines(count))].into());
            screen.parts().iter().map(|part| (part.text.clone(), part.at)).collect::<Vec<_>>()
        };
        assert_eq!(shown(2), [("<0>".into(), [6.0, 142.0]), ("<1>".into(), [6.0, 122.0])]);
        let four = shown(4);
        assert_eq!([four[0].1[1], four[3].1[1]], [162.0, 102.0]);
    }

    #[test]
    fn a_button_tells_its_name_and_its_line_and_is_off_if_nobody_takes_it() {
        let page = Page::read(
            "return {\n{ \"box\", name = \"all\", step = 1, each = { \"button\", press = \"choose\" } },\n\
             { \"button\", press = \"nobody\", colour = 1, off = { 1, 0, 0 } } }",
        );
        let screen = made(&page.unwrap(), [("all".to_owned(), lines(2))].into());
        assert_eq!(screen.presses[&1], Press { name: "choose".into(), line: Some(1), value: 0.0 });
        let off = screen.part(2).unwrap();
        assert_eq!((off.enabled, off.color), (false, Some([1.0, 0.0, 0.0, 1.0])));
    }

    #[test]
    fn a_text_comes_from_the_language_files_or_is_that_of_the_language() {
        let page = Page::read(
            "return { { \"text\", text = { name = \"ui_yes\", en = \"Yes\" } },\n\
             { \"text\", text = { name = \"ui_no\", en = \"No\", zh = \"否\" } } }",
        );
        let screen = made(&page.unwrap(), Data::new());
        assert_eq!(
            texts(&screen).iter().map(|text| text.0).collect::<Vec<_>>(),
            ["Yes, in the files", "否"]
        );
    }

    #[test]
    fn chinese_letters_get_the_room_that_those_of_the_game_have() {
        assert_eq!(spaced("第 3 天（1:05）"), "第 3 天 （ 1:05） ".trim_end());
        assert_eq!(spaced("战 斗 AI"), "战 斗 AI");
    }

    #[test]
    fn pages_turn_and_what_nobody_gives_is_off() {
        let page = Page::read(
            "return { start = { page = \"a\" },\n\
             { \"button\", style = \"tab\", turn = { page = \"b\" }, on = { page = \"b\" } },\n\
             { \"slider\", change = \"size\", least = 10, most = 20 }, { \"check\", change = \"nobody\" },\n\
             { \"box\", when = { page = \"b\" }, { \"text\", text = \"{size}\" } } }",
        );
        let page = page.unwrap();
        let shown = |on: &str| {
            let state = [("page", Datum::Text(on.into())), ("size", Datum::Number(12.0))];
            made(&page, state.map(|(name, datum)| (name.to_owned(), datum)).into())
        };
        let (first, second) = (shown("a"), shown("b"));
        assert_eq!((first.parts().len(), second.parts().len()), (3, 4));
        assert_eq!((first.parts()[0].value, second.parts()[0].value), (0.0, 1.0));
        let slider = &first.parts()[1];
        assert_eq!((slider.value, slider.least, slider.most), (12.0, 10.0, 20.0));
        assert_eq!([slider.enabled, first.parts()[2].enabled], [true, false]);
        assert_eq!(second.parts()[3].text, "12");
    }

    #[test]
    fn numbers_are_worked_out_from_what_is_given() {
        let data = Data::from([
            ("wide".to_owned(), Datum::Number(0.5)),
            ("key".to_owned(), Datum::Text("wi".into())),
            ("word".to_owned(), Datum::Text("five".into())),
        ]);
        let layers = [&data];
        let given = Given { line: None, screen: &layers };
        let out = |text: &str| worked_out(text, &given);
        assert_eq!(out("({wide} + 1.5) * 4 / 2 - -3"), Ok(Some(7.0)));
        assert_eq!(out("{{key}de} * 1000"), Ok(Some(500.0)));
        assert_eq!(out("0xFF * 2"), Ok(Some(510.0)));
        // What nobody gives, or what is no number, leaves room for what stands behind `or`.
        assert_eq!(out("({high} or 0.25) * 4"), Ok(Some(1.0)));
        assert_eq!([out("{high} + 1"), out("{word}"), out("1 / 0")], [Ok(None); 3]);
        for wrong in ["", "1 +", "(1", "1)", "{wide", "one", "1 2", "0x"] {
            assert_eq!(out(wrong), Err(()), "{wrong}");
        }
        assert_eq!(out(&"(".repeat(100_000)), Err(()));
        assert_eq!(out(&"-".repeat(100_000)), Err(()));
    }

    #[test]
    fn texts_of_the_game_get_numbers_where_they_have_room_for_them() {
        let page = Page::read(
            "return { { \"text\", text = { name = \"ui_health\", en = \"%d of %d, %d%%\", \"{now}\", 50 } } }",
        );
        let page = page.unwrap();
        let data = Data::from([("now".to_owned(), Datum::Number(44.0))]);
        let shown = |words: &dyn Fn(&str) -> Option<String>| {
            let speech = Speech { words, language: "en", taken: &|_| true };
            page.make(-1, &[&data], &speech).unwrap().parts()[0].text.clone()
        };
        assert_eq!(shown(&|_| None), "44 of 50, %");
        assert_eq!(shown(&|_| Some("Health: %d/%d".into())), "Health: 44/50");
    }

    #[test]
    fn a_field_shows_what_the_state_has_and_takes_so_many_letters() {
        let page = Page::read(
            "return { start = { name = \"Ada\" },\n\
             { \"input\", write = \"name\", most = 5, style = \"plate\" }, { \"input\", write = \"word\", secret = true } }",
        );
        let screen = made(&page.unwrap(), Data::new());
        let [name, word] = [0, 1].map(|at| &screen.parts()[at]);
        assert_eq!((&*name.text, name.longest, name.enabled), ("Ada", Some(5), true));
        assert_eq!((&*word.text, word.secret, word.longest), ("", true, None));
        assert_eq!(screen.writes[&1], "word");
        let why = Page::read("return {\n{ \"input\" } }").unwrap_err().to_string();
        assert_eq!(why, "line 2: `input` needs `write`");
    }

    #[test]
    fn a_grid_goes_across_and_then_down() {
        let page = Page::read(
            "return { { \"box\", name = \"all\", size = { 0, 50 }, flow = \"grid\", columns = 2, step = { 30, 20 },\n\
             each = { \"text\" } } }",
        );
        let screen = made(&page.unwrap(), [("all".to_owned(), lines(3))].into());
        let places: Vec<_> = screen.parts().iter().map(|part| part.at).collect();
        assert_eq!(places, [[0.0, 30.0], [30.0, 30.0], [0.0, 10.0]]);
    }

    #[test]
    fn what_is_given_counts_before_what_the_file_has() {
        let page = Page::read(
            "return { { \"picture\", name = \"behind\", mesh = \"usual\" },\n\
             { \"text\", name = \"said\", colour = \"{colour}\", text = \"…\" } }",
        );
        let page = page.unwrap();
        let screen = made(&page, Data::new());
        assert_eq!((texts(&screen)[0].0, texts(&screen)[1].0), ("usual", "…"));
        let data = [("behind", Datum::Number(7.0)), ("said", Datum::Text("Hello".into()))];
        let colour = ("colour".to_owned(), Datum::Number(f64::from(0xff_0000)));
        let data = data.map(|(name, datum)| (name.to_owned(), datum)).into_iter().chain([colour]);
        let screen = made(&page, data.collect());
        assert_eq!(screen.parts()[0].kind, Kind::Mesh(7));
        assert_eq!(screen.parts()[1].text, "Hello");
        assert_eq!(screen.parts()[1].color, Some([1.0, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn a_view_shows_a_tableau_or_somebody_and_is_not_there_without_one() {
        let page = Page::read(
            "return { { \"view\", tableau = \"{tableau}\", value = 9 },\n\
             { \"view\", name = \"face\", size = { 200, 100 }, from = { 0, 2, 1 }, toward = { 0, -1, 0 }, fov = 90,\n\
             without = \"head horse\" } }",
        );
        let page = page.unwrap();
        assert_eq!(made(&page, Data::new()).parts().len(), 0);
        let data = [("tableau", 4.0), ("face", 3.0)]
            .map(|(name, number)| (name.to_owned(), Datum::Number(number)));
        let screen = made(&page, data.into());
        assert_eq!(screen.parts()[0].kind, Kind::Tableau { mesh: -1, tableau: 4, value: 9 });
        let view = screen.parts()[1].view.clone().unwrap();
        assert_eq!((view.person, view.left_out), (3, 0x110));
        // At 0.1 it sees 0.2 up with 90 degrees, and twice as much across.
        assert!((view.lens.sees[0] - 0.4).abs() + (view.lens.sees[1] - 0.2).abs() < 1e-6);
        assert_eq!(view.lens.stand.axes, [[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]]);
    }

    #[test]
    fn a_compass_lies_on_the_ground_below_the_view() {
        let page = Page::read(
            "return { { \"picture\", mesh = \"compass\", at = { 500, 375 }, lies = { \"{heading}\", \"{tilt}\" } } }",
        );
        let page = page.unwrap();
        let turn = |heading: f64, tilt: f64| {
            let data = [("heading", heading), ("tilt", tilt)]
                .map(|(name, number)| (name.to_owned(), Datum::Number(number)));
            let turn = made(&page, data.into()).parts()[0].turn.unwrap();
            turn.map(|side| side.map(|part| part.round() as i32))
        };
        // From above, north is up. A view to the west has it on its right, and from the side it is behind.
        assert_eq!(turn(0.0, 90.0), [[1, 0, 0], [0, 1, 0], [0, 0, 1]]);
        assert_eq!(turn(90.0, 90.0), [[0, -1, 0], [1, 0, 0], [0, 0, 1]]);
        assert_eq!(turn(0.0, 0.0), [[1, 0, 0], [0, 0, -1], [0, 1, 0]]);
    }

    #[test]
    fn the_picture_of_a_menu_lies_over_the_parchment() {
        let (_, menu) = ORIGINAL.iter().find(|(name, _)| *name == "menu").unwrap();
        let page = Page::read(menu).unwrap();
        let meshes = |data: Data| -> Vec<_> {
            let screen = made(&page, data);
            let pictures = screen.parts().iter().filter(|part| part.kind == Kind::Named);
            pictures.map(|part| part.text.clone()).collect()
        };
        assert_eq!(meshes(Data::new()), ["load_window"]);
        let picture = Datum::Text("pic_town".into());
        assert_eq!(meshes([("background".into(), picture)].into()), ["load_window", "pic_town"]);
    }

    #[test]
    fn mistakes_name_their_line_and_what_was_meant() {
        assert_eq!(
            wrong("return {\n\t{ \"text\", colr = 1 },\n}"),
            "line 2: `text` has no `colr`\n    Did you mean `colour`?"
        );
        assert_eq!(
            wrong("return {\n\t{ \"txt\" },\n}"),
            "line 2: there is no part `txt`\n    Did you mean `text`?"
        );
        // Also in a line that nothing is given for yet.
        let each = "return { { \"box\", name = \"all\",\n each = { \"text\", at = \"left\" } } }";
        assert_eq!(wrong(each), "line 2: `at` has to be a number, and is the text \"left\"");
        assert!(wrong("return { { \"text\", align = \"middle\" } }").contains("center"));
    }

    #[test]
    fn a_change_goes_to_the_part_that_it_names() {
        let mut page = Page::read(
            "return { { \"box\", { \"text\", name = \"said\", text = \"a\" } }, { \"text\", name = \"hint\" } }",
        )
        .unwrap();
        let change = "return { dark = true, { \"said\", text = \"b\" }, { remove = \"hint\" },\n\
                      { after = \"said\", { \"text\", text = \"c\" } } }";
        page.change(change).unwrap();
        let screen = made(&page, Data::new());
        assert_eq!(texts(&screen).iter().map(|text| text.0).collect::<Vec<_>>(), ["b", "c"]);
        assert!(screen.dark);
        // One that is wrong leaves everything as it was.
        let before = page.clone();
        let why =
            page.change("return { { remove = \"said\" },\n{ \"sad\", scale = 2 } }").unwrap_err();
        assert_eq!(why.to_string(), "line 2: no part is named `sad`\n    There are none.");
        assert_eq!(page, before);
    }

    #[test]
    fn the_screens_of_the_original_can_be_read() {
        for (name, text) in ORIGINAL.into_iter().chain(SEALED) {
            Page::read(text).unwrap_or_else(|why| panic!("{name}: {why}"));
        }
    }
}
