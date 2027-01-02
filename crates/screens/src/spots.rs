//! What the player can touch, and what comes of it.

use crate::{Kind, Part, Place, Screens, controls};

/// A piece of a control that does something of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Zone {
    /// The part itself: it is pressed, or a list is opened with it.
    Whole,
    /// One less, and one more.
    Less,
    More,
    /// A line of a list, from 0.
    Item(u32),
    /// Its handle comes to the pointer.
    Track,
    /// Keys write into it.
    Typing,
    /// The room of something that scrolls, and the handle that scrolls it.
    Room,
    Handle,
}

/// Where something can be touched. Edges are left, lower, right and upper, in units of the window, which is 1000
/// wide and 750 high.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub presentation: i64,
    pub part: u32,
    pub zone: Zone,
    pub edges: [f32; 4],
    /// Where its part lies on the screen.
    pub at: Place,
    /// A unit of its screen in units of the window. They differ where a screen keeps its shape.
    pub unit: Place,
    /// For what scrolls: how far it can be scrolled, in units.
    pub reach: f32,
}

impl Spot {
    pub fn has(&self, [x, y]: Place) -> bool {
        let [left, lower, right, upper] = self.edges;
        (left..right).contains(&x) && (lower..upper).contains(&y)
    }

    fn part(&self) -> [i64; 2] {
        [self.presentation, i64::from(self.part)]
    }
}

/// What the player does. Buttons of the mouse are 0, 1 and 2 for the left, the right and the middle one.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// The pointer is there now, in units of the window.
    Move(Place),
    Down(u8),
    Up(u8),
    /// Notches of the wheel, away from the player.
    Wheel(f32),
    Write(String),
    /// Takes away the last letter.
    Erase,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Enter,
    Leave,
    /// With a button of the mouse.
    Press(u8),
    /// It has this value now, or another text.
    Change(f64),
}

/// Something that has happened to a part, for the triggers of its presentation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Happened {
    pub presentation: i64,
    pub part: i64,
    pub what: What,
}

/// What the player is touching.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Touched {
    /// Everything under the pointer: the presentation and the part of each.
    under: Vec<[i64; 2]>,
    /// The control under the pointer, and the one that was pressed and is still held.
    pub(crate) over: Option<([i64; 2], Zone)>,
    held: Option<([i64; 2], Zone)>,
    /// The part whose list is open.
    open: Option<[i64; 2]>,
}

/// A scroll by one notch of the wheel, in units.
const NOTCH: f32 = 40.0;

impl Kind {
    /// The player can do something with it.
    pub fn is_control(self) -> bool {
        !matches!(
            self,
            Self::Text(_)
                | Self::Mesh(_)
                | Self::Named
                | Self::Tableau { .. }
                | Self::Item(_)
                | Self::Plate
                | Self::View
        )
    }

    /// Keys write a text into it.
    pub fn is_typed(self) -> bool {
        matches!(self, Self::TextBox | Self::SimpleTextBox)
    }
}

impl Screens {
    pub(crate) fn touch(&self, part: [i64; 2]) -> controls::Touch {
        let of = |touched: Option<([i64; 2], Zone)>| {
            touched.filter(|(touched, _)| *touched == part).map(|(_, zone)| zone)
        };
        let Touched { over, held, open, .. } = &self.touched;
        controls::Touch {
            over: of(*over),
            held: of(*held),
            open: *open == Some(part),
            typing: self.focus == Some(part),
        }
    }

    /// Whether the pointer is over a part, whatever lies over it.
    pub(crate) fn is_under(&self, part: [i64; 2]) -> bool {
        self.touched.under.binary_search(&part).is_ok()
    }

    /// The player holds nothing any more, and types into nothing.
    pub(crate) fn let_go(&mut self) {
        (self.touched.held, self.touched.open, self.focus) = (None, None, None);
    }

    fn find(&mut self, [presentation, part]: [i64; 2]) -> Option<&mut Part> {
        self.of(presentation)?.part_mut(part)
    }

    /// Does what the player does. `spots` are those of the last picture, since the player touches what is seen.
    /// The answer is what has happened, in order.
    pub fn act(&mut self, act: &Act, spots: &[Spot]) -> Vec<Happened> {
        let own: Vec<Spot>;
        let spots = match self.sealed() {
            Some(number) => {
                own = spots.iter().filter(|spot| spot.part()[0] == number).copied().collect();
                &own
            }
            None => spots,
        };
        let mut out = vec![];
        if let Act::Move(place) = act {
            self.pointer = *place;
        }
        self.look_under(spots, &mut out);
        match act {
            Act::Move(_) => self.pull(spots, &mut out),
            Act::Down(button) => {
                if let Some(top) = self.top(spots, |_| true) {
                    let [presentation, part] = top.part();
                    out.push(Happened { presentation, part, what: What::Press(*button) });
                }
                if *button == 0 {
                    self.touched.held = self.touched.over;
                    let typing = self.touched.held.filter(|(_, zone)| *zone == Zone::Typing);
                    self.focus = typing.map(|(part, _)| part);
                    // A list closes when something else is pressed.
                    let held = self.touched.held.map(|(part, _)| part);
                    self.touched.open = self.touched.open.filter(|open| Some(*open) == held);
                    self.pull(spots, &mut out);
                    self.drag(1.0, &mut out);
                }
            }
            Act::Up(0) => {
                let held = self.touched.held.take();
                if held.is_some_and(|(part, _)| self.drags(part)) {
                    if held != self.touched.over {
                        self.drag(0.0, &mut out);
                    }
                } else if let Some((part, zone)) = held.filter(|_| held == self.touched.over) {
                    self.press(part, zone, &mut out);
                }
            }
            Act::Up(_) => {}
            Act::Wheel(notches) => {
                let room = self.top(spots, |spot| spot.zone == Zone::Room);
                if let Some(spot) = room
                    && let Some(part) = self.find(spot.part())
                {
                    let scrolled = part.scrolled[1] - notches * NOTCH;
                    part.scrolled[1] = scrolled.min(spot.reach).max(0.0);
                }
            }
            Act::Write(text) => self.write_into(&mut out, |old| old.push_str(text)),
            Act::Erase => self.write_into(&mut out, |old| {
                old.pop();
            }),
        }
        out
    }

    /// The uppermost spot under the pointer of those that count.
    fn top<'s>(&self, spots: &'s [Spot], counts: impl Fn(&Spot) -> bool) -> Option<&'s Spot> {
        spots.iter().rev().find(|spot| counts(spot) && spot.has(self.pointer))
    }

    /// Sees what lies under the pointer now, and tells what it has come to and what it has left.
    fn look_under(&mut self, spots: &[Spot], out: &mut Vec<Happened>) {
        let mut under: Vec<_> =
            spots.iter().filter(|spot| spot.has(self.pointer)).map(Spot::part).collect();
        under.sort_unstable();
        under.dedup();
        let happened = |[presentation, part]: [i64; 2], what| Happened { presentation, part, what };
        let before = std::mem::replace(&mut self.touched.under, under);
        let now = &self.touched.under;
        let left = before.iter().filter(|part| now.binary_search(part).is_err());
        out.extend(left.map(|part| happened(*part, What::Leave)));
        let come = now.iter().filter(|part| before.binary_search(part).is_err());
        out.extend(come.map(|part| happened(*part, What::Enter)));
        let acts = |spot: &Spot| {
            let screen = self.open.iter().find(|screen| screen.presentation == spot.presentation);
            let part = screen.filter(|s| !s.read_only).and_then(|s| s.part(spot.part.into()));
            let handle = spot.zone == Zone::Handle;
            part.is_some_and(|part| handle || part.enabled && part.kind.is_control())
                && spot.zone != Zone::Room
        };
        self.touched.over = self.top(spots, acts).map(|spot| (spot.part(), spot.zone));
    }

    /// Brings a handle that is held to the pointer.
    fn pull(&mut self, spots: &[Spot], out: &mut Vec<Happened>) {
        let Some((of, zone)) = self.touched.held else { return };
        let Some(spot) = spots.iter().find(|spot| spot.part() == of && spot.zone == zone) else {
            return;
        };
        let (pointer, controls) = (self.pointer, self.controls.0.clone());
        let Some(part) = self.find(of) else { return };
        match zone {
            Zone::Track => {
                let right = (pointer[0] - spot.at[0]) / spot.unit[0] / part.scale[0];
                let value = controls.slid(part, right);
                if value != part.value {
                    part.value = value;
                    let [presentation, part] = of;
                    out.push(Happened { presentation, part, what: What::Change(value) });
                }
            }
            Zone::Handle => {
                let [_, lower, _, upper] = spot.edges;
                let share = ((upper - pointer[1]) / (upper - lower)).clamp(0.0, 1.0);
                part.scrolled[1] = share * spot.reach;
            }
            _ => {}
        }
    }

    fn drags(&mut self, part: [i64; 2]) -> bool {
        self.find(part).is_some_and(|part| part.drags)
    }

    /// Tells that something is taken from what is under the pointer, or dropped there: 1 or 0.
    fn drag(&mut self, value: f64, out: &mut Vec<Happened>) {
        if let Some((of, _)) = self.touched.over
            && self.drags(of)
        {
            let [presentation, part] = of;
            out.push(Happened { presentation, part, what: What::Change(value) });
        }
    }

    /// Does what a control does when it was pressed and let go.
    fn press(&mut self, of: [i64; 2], zone: Zone, out: &mut Vec<Happened>) {
        let open = self.touched.open;
        let Some(part) = self.find(of) else { return };
        let last = part.items.len() as f64 - 1.0;
        let before = part.value;
        let mut opens = false;
        match (part.kind, zone) {
            (Kind::Combo, Zone::Whole) => opens = open != Some(of),
            (Kind::Combo | Kind::ListBox, Zone::Item(n)) => part.value = n.into(),
            // From the last one it goes to the first.
            (Kind::ComboLabel, Zone::Less) => {
                part.value = if before <= 0.0 { last.max(0.0) } else { before - 1.0 };
            }
            (Kind::ComboLabel, Zone::More) => {
                part.value = if before >= last { 0.0 } else { before + 1.0 };
            }
            (Kind::NumberBox | Kind::WideNumber, Zone::Less) => {
                part.value = (before - 1.0).max(part.least)
            }
            (Kind::NumberBox | Kind::WideNumber, Zone::More) => {
                part.value = (before + 1.0).min(part.most)
            }
            (Kind::CheckBox { .. } | Kind::Check, Zone::Whole) => {
                part.value = f64::from(before == 0.0);
            }
            (_, Zone::Whole) if part.stays_down => {
                part.value = f64::from(before == 0.0 || !part.comes_up);
            }
            _ => {}
        }
        let (kind, value) = (part.kind, part.value);
        self.touched.open = opens.then_some(of);
        // Buttons and lists tell each press, and the others what has changed.
        let tells = match kind {
            Kind::Combo => matches!(zone, Zone::Item(_)),
            Kind::Slider | Kind::TextBox | Kind::SimpleTextBox => false,
            Kind::NumberBox | Kind::WideNumber | Kind::ComboLabel => value != before,
            _ => true,
        };
        if tells {
            let [presentation, part] = of;
            out.push(Happened { presentation, part, what: What::Change(value) });
        }
    }

    /// Changes the text that keys write into.
    fn write_into(&mut self, out: &mut Vec<Happened>, change: impl FnOnce(&mut String)) {
        let Some([presentation, part]) = self.focus else { return };
        let Some(screen) = self.of(presentation) else { return };
        let Some(old) = screen.part(part) else { return };
        let (kind, least, most, value) = (old.kind, old.least, old.most, old.value);
        let longest = old.longest;
        let mut text = match kind {
            Kind::NumberBox | Kind::WideNumber => format!("{value}"),
            _ => old.text.clone(),
        };
        let before = text.clone();
        change(&mut text);
        if let Some((end, _)) = longest.and_then(|longest| text.char_indices().nth(longest)) {
            text.truncate(end);
        }
        let mut value = 0.0;
        if matches!(kind, Kind::NumberBox | Kind::WideNumber) {
            // What is no number leaves it as it was.
            let Ok(written) = (if text.is_empty() { "0" } else { &text }).parse::<f64>() else {
                return;
            };
            value = written.min(most).max(least);
            if let Some(part) = screen.part_mut(part) {
                part.value = value;
            }
        } else if screen.set_text(part, &text).is_err() {
            return;
        }
        if text != before {
            out.push(Happened { presentation, part, what: What::Change(value) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Aim, Blending, Data, Datum, Font, Opened, Page, Pages, Press, Screen, Shape, ShapeCorner,
        Shelf, Speech, draw,
    };
    use std::rc::Rc;

    /// Every mesh is 100 units wide and high.
    #[derive(Debug)]
    struct Squares(Font, Rc<[Shape]>);

    impl Shelf for Squares {
        fn font(&self) -> &Font {
            &self.0
        }

        fn own_font(&self) -> Option<&Font> {
            Some(self.font())
        }

        fn mesh(&self, _: i64) -> Rc<[Shape]> {
            self.1.clone()
        }

        fn named(&self, _: &str) -> Rc<[Shape]> {
            self.1.clone()
        }

        fn material(&self, _: &str) -> (Blending, i8) {
            (Blending::Over, 0)
        }
    }

    fn squares() -> Squares {
        let font = "<FontData width=\"100\" height=\"100\" font_size=\"20\">\
            <character code=\"65\" u=\"10\" v=\"20\" w=\"20\" h=\"30\" postshift=\"10\" />";
        let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let corner =
            |[x, y]: [f32; 2]| ShapeCorner { place: [x * 0.1, y * 0.1, 0.0], ..Default::default() };
        let corners = corners.map(corner).to_vec();
        let shape = Shape { corners, picture: 0, blending: Blending::Over, order: 0 };
        Squares(Font::read(font).unwrap(), [shape].into())
    }

    /// Presentation 3 with one part at 500, 300.
    fn with(kind: Kind, make: impl FnOnce(&mut Screen)) -> Screens {
        let mut screens = Screens::default();
        screens.open(Opened { presentation: 3, flags: 0, background: 0 }).unwrap();
        let screen = screens.active().unwrap();
        screen.create(kind, "").unwrap();
        screen.part_mut(0).unwrap().set(Aim::At([500.0, 300.0]));
        make(screen);
        screens
    }

    /// Does one thing after the other, in a window of this size.
    fn act_in(screens: &mut Screens, size: [f32; 2], acts: &[Act]) -> Vec<Happened> {
        let shelf = squares();
        let one = |act| {
            let spots = draw(screens, &shelf, size).spots;
            screens.act(act, &spots)
        };
        acts.iter().flat_map(one).collect()
    }

    /// The values that the part gets when the player does this.
    fn values(screens: &mut Screens, acts: &[Act]) -> Vec<f64> {
        let happened = act_in(screens, [1000.0, 750.0], acts).into_iter();
        let changed = happened.filter_map(|happened| match happened.what {
            What::Change(value) => Some(value),
            _ => None,
        });
        changed.collect()
    }

    fn click(x: f32, y: f32) -> [Act; 3] {
        [Act::Move([x, y]), Act::Down(0), Act::Up(0)]
    }

    fn items(count: usize) -> impl FnOnce(&mut Screen) {
        move |screen| (0..count).for_each(|_| screen.add_item(0, "A").unwrap())
    }

    #[test]
    fn a_button_counts_when_it_is_let_go_where_it_was_pressed() {
        let mut screens = with(Kind::ImageButton { up: 1, down: 2 }, |_| ());
        assert_eq!(values(&mut screens, &click(550.0, 350.0)), [0.0]);
        let beside = [Act::Move([550.0, 350.0]), Act::Down(0), Act::Move([10.0, 10.0]), Act::Up(0)];
        assert!(values(&mut screens, &beside).is_empty());
    }

    #[test]
    fn a_button_that_stays_down_comes_up_when_it_is_pressed_again() {
        let mut screens = with(Kind::ImageButton { up: 1, down: 2 }, |screen| {
            let part = screen.part_mut(0).unwrap();
            (part.stays_down, part.comes_up) = (true, true);
        });
        let twice = [click(550.0, 350.0), click(550.0, 350.0)].concat();
        assert_eq!(values(&mut screens, &twice), [1.0, 0.0]);
    }

    #[test]
    fn a_slider_follows_the_pointer_for_as_long_as_it_is_held() {
        let mut screens = with(Kind::Slider, |screen| {
            screen.part_mut(0).unwrap().most = 100.0;
        });
        // Its mesh begins 122 units left of its place, and its handle goes 116 to either side.
        let acts = [Act::Move([442.0, 310.0]), Act::Down(0), Act::Move([558.0, 700.0])];
        assert_eq!(values(&mut screens, &acts), [25.0, 75.0]);
        assert_eq!(values(&mut screens, &[Act::Move([5000.0, 0.0])]), [100.0]);
        assert!(values(&mut screens, &[Act::Up(0), Act::Move([500.0, 310.0])]).is_empty());
        // One for a share goes by smaller steps.
        let mut screens = with(Kind::Slider, |screen| {
            let part = screen.part_mut(0).unwrap();
            (part.most, part.step) = (1.0, 0.25);
        });
        let acts = [Act::Move([442.0, 310.0]), Act::Down(0), Act::Move([530.0, 310.0])];
        assert_eq!(values(&mut screens, &acts), [0.25, 0.75]);
    }

    #[test]
    fn a_label_with_arrows_goes_around() {
        let mut screens = with(Kind::ComboLabel, items(3));
        let left = click(500.0 - 160.0, 310.0);
        let right = click(500.0 + 130.0, 310.0);
        assert_eq!(values(&mut screens, &left), [2.0]);
        assert_eq!(values(&mut screens, &[right.clone(), right].concat()), [0.0, 1.0]);
    }

    #[test]
    fn a_list_opens_and_closes_with_what_is_chosen() {
        let mut screens = with(Kind::Combo, items(3));
        let below = |line: f32| click(400.0, 300.0 - 29.15 * line + 5.0);
        assert!(values(&mut screens, &below(2.0)).is_empty());
        assert!(values(&mut screens, &click(400.0, 330.0)).is_empty());
        assert_eq!(values(&mut screens, &below(3.0)), [2.0]);
        assert!(values(&mut screens, &below(2.0)).is_empty());
    }

    #[test]
    fn a_number_stays_between_its_limits() {
        let mut screens = with(Kind::NumberBox, |screen| {
            let part = screen.part_mut(0).unwrap();
            (part.least, part.most, part.value) = (0.0, 101.0, 100.0);
        });
        let more = click(500.0 + 56.0, 300.0 + 20.0);
        assert_eq!(values(&mut screens, &[more.clone(), more].concat()), [101.0]);
        let mut typed = click(510.0, 310.0).to_vec();
        typed.extend([Act::Erase, Act::Erase, Act::Write("x".into()), Act::Write("7".into())]);
        assert_eq!(values(&mut screens, &typed), [10.0, 1.0, 17.0]);
    }

    #[test]
    fn limits_that_are_turned_around_count_as_they_are_meant() {
        let mut screens = with(Kind::NumberBox, |screen| {
            screen.part_mut(0).unwrap().set_limits(9.0, 2.0);
        });
        let mut typed = click(510.0, 310.0).to_vec();
        typed.push(Act::Write("7".into()));
        assert_eq!(values(&mut screens, &typed), [7.0]);
        assert_eq!(values(&mut screens, &[Act::Write("7".into()), Act::Erase]), [9.0, 2.0]);
        // Those that are no numbers leave the limits as they were.
        let part = screens.active().unwrap().part_mut(0).unwrap();
        part.set_limits(f64::NAN, 5.0);
        assert_eq!([part.least, part.most], [2.0, 9.0]);
    }

    #[test]
    fn what_is_dragged_is_taken_at_once_and_dropped_where_the_button_comes_up() {
        let place = |x: f32| Act::Move([x, 350.0]);
        // Two of them, 100 units wide, and nothing at 800.
        let run = |acts: &[Act]| {
            let mut screens =
                with(Kind::Styled("saved_game"), |screen| screen.part_mut(0).unwrap().drags = true);
            let other = screens.active().unwrap();
            let made = other.create(Kind::Styled("saved_game"), "").unwrap();
            let part = other.part_mut(made).unwrap();
            (part.at, part.drags) = ([700.0, 300.0], true);
            let happened = act_in(&mut screens, [1000.0, 750.0], acts);
            let told = happened.iter().filter_map(|happened| match happened.what {
                What::Change(value) => Some((happened.part, value)),
                _ => None,
            });
            told.collect::<Vec<_>>()
        };
        let [down, up] = [Act::Down(0), Act::Up(0)];
        assert_eq!(run(&[place(510.0), down.clone(), up.clone()]), [(0, 1.0)]);
        let moved = [place(510.0), down.clone(), place(710.0), up.clone()];
        assert_eq!(run(&moved), [(0, 1.0), (1, 0.0)]);
        assert_eq!(run(&[place(510.0), down, place(20.0), up]), [(0, 1.0)]);
    }

    #[test]
    fn letters_go_into_the_box_that_was_pressed_last() {
        let mut screens = with(Kind::SimpleTextBox, |_| ());
        let text = |screens: &Screens| screens.screens()[0].part(0).unwrap().text.clone();
        values(&mut screens, &[Act::Write("a".into())]);
        assert_eq!(text(&screens), "");
        values(&mut screens, &click(510.0, 310.0));
        values(&mut screens, &[Act::Write("战".into()), Act::Write("b".into()), Act::Erase]);
        assert_eq!(text(&screens), "战");
        values(&mut screens, &click(10.0, 10.0));
        values(&mut screens, &[Act::Write("c".into())]);
        assert_eq!(text(&screens), "战");
    }

    #[test]
    fn the_pointer_tells_what_it_comes_to_what_it_presses_and_what_it_leaves() {
        let mut screens = with(Kind::Mesh(1), |_| ());
        let acts = [Act::Move([550.0, 350.0]), Act::Down(1), Act::Up(1), Act::Move([10.0, 10.0])];
        let happened = act_in(&mut screens, [1000.0, 750.0], &acts);
        let what: Vec<_> = happened.iter().map(|happened| happened.what).collect();
        assert_eq!(what, [What::Enter, What::Press(1), What::Leave]);
        assert!(happened.iter().all(|h| (h.presentation, h.part) == (3, 0)));
    }

    #[test]
    fn a_screen_to_look_at_cannot_be_touched() {
        let mut screens = Screens::default();
        screens.open(Opened { presentation: 3, flags: 1, background: 0 }).unwrap();
        screens.active().unwrap().create(Kind::ImageButton { up: 1, down: 2 }, "").unwrap();
        assert!(!screens.wants_pointer());
        assert!(values(&mut screens, &click(50.0, 50.0)).is_empty());
    }

    #[test]
    fn what_scrolls_goes_with_the_wheel_and_not_beyond_its_end() {
        let mut screens = with(Kind::Text(crate::Flags::SCROLLS), |screen| {
            screen.set_text(0, &"A ^".repeat(20).replace('^', "\n")).unwrap();
            screen.part_mut(0).unwrap().size = Some([200.0, 100.0]);
        });
        let scrolled = |screens: &Screens| screens.screens()[0].part(0).unwrap().scrolled[1];
        values(&mut screens, &[Act::Move([550.0, 350.0]), Act::Wheel(-1.0)]);
        assert_eq!(scrolled(&screens), 40.0);
        values(&mut screens, &[Act::Wheel(-1000.0)]);
        // 21 lines of 21.6 in a room of 100.
        assert!((scrolled(&screens) - (21.0 * 21.6 - 100.0)).abs() < 0.1, "{}", scrolled(&screens));
        values(&mut screens, &[Act::Wheel(1000.0)]);
        assert_eq!(scrolled(&screens), 0.0);
    }

    /// What the engine hears of clicks on one of its screens.
    fn pressed(name: &str, lines: Datum, size: [f32; 2], acts: &[Act]) -> Vec<Press> {
        let (mut screens, pages) = (Screens::default(), Pages::default());
        let speech = Speech { words: &|_| None, language: "en", taken: &|_| true };
        let list = if name == "menu" { "choices" } else { "lines" };
        let data = [(list.to_owned(), lines)].into();
        screens.show(&pages, name, Some((&data, &speech)));
        let happened = act_in(&mut screens, size, acts);
        happened.iter().filter_map(|happened| screens.pressed(happened)).collect()
    }

    /// Lines that say `A`, with this name for a press. On the main menu they are at 0.48, 0.44 and so on.
    fn lines(press: &str, count: usize) -> Datum {
        let line = |number: usize| {
            let high = ("y".to_owned(), Datum::Number(0.48 - 0.04 * number as f64));
            let texts = [("text", "A"), ("press", press)];
            let texts = texts.map(|(name, text)| (name.to_owned(), Datum::Text(text.to_owned())));
            texts.into_iter().chain([high]).collect()
        };
        Datum::Lines((0..count).map(line).collect())
    }

    #[test]
    fn a_choice_of_a_menu_is_told_by_its_place() {
        let second = click(332.0, 235.0 - 40.0 + 10.0);
        let pressed = pressed("menu", lines("", 3), [1000.0, 750.0], &second);
        assert_eq!(pressed, [Press { name: "choose".into(), line: Some(1), value: 0.0 }]);
    }

    #[test]
    fn what_is_written_into_a_field_is_the_state_of_its_page() {
        let mut pages = Pages::default();
        let page = "return { start = { name = \"\" }, { \"input\", write = \"name\", at = { 500, 300 }, most = 3 },
            { \"text\", when = { name = \"\" }, text = \"*\", at = { 500, 300 } } }";
        pages.set("talk", Some(Page::read(page).unwrap()));
        let data = Data::new();
        let speech = Speech { words: &|_| None, language: "en", taken: &|_| true };
        let mut screens = Screens::default();
        let write = ["A", "d", "a", "!"].map(|letter| Act::Write(letter.into()));
        for act in click(510.0, 310.0).into_iter().chain(write) {
            screens.show(&pages, "talk", Some((&data, &speech)));
            for happened in act_in(&mut screens, [1000.0, 750.0], &[act]) {
                screens.pressed(&happened);
            }
        }
        assert_eq!(screens.state(&pages, "talk", "name"), Some(&Datum::Text("Ada".into())));
    }

    #[test]
    fn a_screen_that_keeps_its_shape_is_touched_where_it_is_seen() {
        // In a window as high as wide, a picture of 16 to 9 takes the middle 9/16 of the height.
        let line = 470.9 - 40.0 + 10.0;
        let seen = 750.0 * (0.5 - 9.0 / 32.0) + line * 9.0 / 16.0;
        let pressed =
            pressed("main_menu", lines("new_game", 2), [900.0, 900.0], &click(145.0, seen));
        assert_eq!(pressed, [Press { name: "new_game".into(), line: Some(1), value: 0.0 }]);
    }
}
