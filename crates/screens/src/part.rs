//! What a screen is made of.

use crate::View;
use std::sync::Arc;

/// Places and lengths on a screen are thousandths of its width, from the lower left corner. It is 750 high,
/// whatever shape the window has.
pub type Place = [f32; 2];

/// The size of a text to which a script gives none.
pub const LETTERS: f32 = 1.2;

/// Red, green, blue and alpha, from 0 to 1, as they are written: 0x80 is a half.
pub type Color = [f32; 4];

/// How a text lies at its place, by the flags of the original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags(pub u32);

impl Flags {
    pub const LEFT: Self = Self(0x4);
    pub const RIGHT: Self = Self(0x8);
    pub const CENTER: Self = Self(0x10);
    pub const DOUBLE_SPACE: Self = Self(0x800);
    pub const MIDDLE: Self = Self(0x1000);
    pub const SCROLLS: Self = Self(0x2000);
    pub const SINGLE_LINE: Self = Self(0x8000);
    pub const RIM: Self = Self(0x1_0000);
    pub const SCROLLS_2: Self = Self(0x2_0000);
    /// WSE2 has added these two.
    pub const SCROLLS_ACROSS: Self = Self(0x4_0000);
    pub const SCROLLS_ACROSS_2: Self = Self(0x8_0000);
    /// For the windows of the engine: it hangs from the upper edge of its room, and nothing of it is cut off.
    pub(crate) const HANGS: Self = Self(0x4000_0000);

    pub fn has(self, flag: Self) -> bool {
        self.0 & flag.0 != 0
    }

    pub fn scrolls(self) -> bool {
        let any = Self::SCROLLS.0 | Self::SCROLLS_2.0;
        self.has(Self(any | Self::SCROLLS_ACROSS.0 | Self::SCROLLS_ACROSS_2.0))
    }
}

/// What a part shows and does. Numbers name meshes, items and tableaus of the module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text(Flags),
    Mesh(i64),
    /// A mesh by its name in the files, which is the text of the part.
    Named,
    /// A picture that a script draws: a mesh, or none for a square, with a tableau and its value.
    Tableau {
        mesh: i64,
        tableau: i64,
        value: i64,
    },
    Item(i64),
    /// Somebody, see [`Part::view`].
    View,
    /// Something dark behind the parts in it, as wide and as high as they need.
    Plate,
    /// On screens of the engine: a button with this look in `controls.lua`, and something that is on or off.
    Styled(&'static str),
    Check,
    /// The same as [`Self::NumberBox`], wider.
    WideNumber,
    /// A text that can be pressed.
    Button(Flags),
    /// What the player can say in a talk.
    Answer,
    /// In the style of the menus, and in that of battles.
    GameButton,
    InGameButton,
    /// The second mesh is seen while it is pressed.
    ImageButton {
        up: i64,
        down: i64,
    },
    TableauButton {
        mesh: i64,
        tableau: i64,
        value: i64,
    },
    CheckBox {
        off: i64,
        on: i64,
    },
    Slider,
    Progress,
    NumberBox,
    /// A list that opens, and one that is turned over with arrows.
    Combo,
    ComboLabel,
    ListBox,
    TextBox,
    SimpleTextBox,
}

/// How something makes room for a text above it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Below {
    /// The number of the text.
    pub part: i64,
    /// Where the text has to end for everything to stay in its place.
    pub top: f32,
    /// How far down it can go.
    pub most: f32,
}

/// What changes over some time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    At(Place),
    Scale(Place),
    /// Red, green and blue alone.
    Color([f32; 3]),
    Alpha(f32),
    HoverColor([f32; 3]),
    HoverAlpha(f32),
}

/// A change on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub from: Aim,
    pub to: Aim,
    /// Milliseconds since the screen was opened.
    pub begins: f64,
    pub lasts: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub kind: Kind,
    /// The part that it lies in. Its place counts from there.
    pub inside: Option<u32>,
    pub at: Place,
    /// Times its natural size.
    pub scale: Place,
    /// The room of what scrolls.
    pub size: Option<Place>,
    /// Where the right, the front and the upper side of a mesh point to, if it is turned.
    pub turn: Option<[[f32; 3]; 3]>,
    pub color: Option<Color>,
    /// While the pointer is over it.
    pub hover: Option<Color>,
    pub alpha: f32,
    pub shown: bool,
    pub enabled: bool,
    /// A button that stays down once it is pressed, and one that comes up again when it is pressed then.
    pub stays_down: bool,
    pub comes_up: bool,
    /// The material that its mesh has instead of its own.
    pub material: String,
    pub text: String,
    pub tooltip: String,
    pub value: f64,
    pub least: f64,
    pub most: f64,
    /// How far it is from one value of a slider to the next.
    pub step: f64,
    /// What can be chosen, in the order in which it was added.
    pub items: Vec<String>,
    /// How far it has been scrolled, across and down.
    pub scrolled: Place,
    /// It lies nearer than what was made after it by so much.
    pub lift: f32,
    pub changes: Vec<Change>,
    /// It goes down to make room for a text above it.
    pub below: Option<Below>,
    /// A mesh is stretched to this width and height, whatever its own are.
    pub fit: Option<Place>,
    /// It counts as pressed at once, and once more when the player lets go over another one.
    pub drags: bool,
    /// It lies at the pointer.
    pub follows: bool,
    /// Letters that can be written into it.
    pub longest: Option<usize>,
    /// What is written shows as stars.
    pub secret: bool,
    /// How high the rows in it reach. Without rows its parts say so.
    pub rows: Option<f32>,
    /// How much wider than usual the bar beside it is if it scrolls.
    pub bar: f32,
    /// Whom it shows, and how.
    pub view: Option<Arc<View>>,
}

impl Part {
    /// The number that it stands for: where a slider is, what a box holds, and which line of a list is chosen. Nothing
    /// else has one.
    pub fn number(&self) -> Option<i64> {
        let has_one = matches!(
            self.kind,
            Kind::Slider
                | Kind::NumberBox
                | Kind::WideNumber
                | Kind::Combo
                | Kind::ComboLabel
                | Kind::ListBox
        );
        has_one.then(|| self.value.round() as i64)
    }

    /// Whether a button can stay down.
    pub fn is_button(&self) -> bool {
        matches!(
            self.kind,
            Kind::Button(_)
                | Kind::GameButton
                | Kind::InGameButton
                | Kind::ImageButton { .. }
                | Kind::TableauButton { .. }
        )
    }

    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            inside: None,
            at: [0.0; 2],
            scale: match kind {
                Kind::Text(_) | Kind::Button(_) => [LETTERS; 2],
                _ => [1.0; 2],
            },
            size: None,
            turn: None,
            color: None,
            hover: None,
            alpha: 1.0,
            shown: true,
            enabled: true,
            stays_down: false,
            comes_up: false,
            material: String::new(),
            text: String::new(),
            tooltip: String::new(),
            value: 0.0,
            least: 0.0,
            most: 0.0,
            step: 1.0,
            items: vec![],
            scrolled: [0.0; 2],
            lift: 0.0,
            changes: vec![],
            below: None,
            fit: None,
            drags: false,
            follows: false,
            longest: None,
            secret: false,
            rows: None,
            bar: 1.0,
            view: None,
        }
    }

    /// The least and the most that its value can be, in either order. Nothing happens if one is no number.
    pub fn set_limits(&mut self, a: f64, b: f64) {
        if a.is_finite() && b.is_finite() {
            (self.least, self.most) = (a.min(b), a.max(b));
        }
    }

    /// The same thing as `aim`, as it is now.
    fn now(&self, aim: Aim) -> Aim {
        let rgb = |color: Option<Color>| color.map_or([0.0; 3], |[r, g, b, _]| [r, g, b]);
        match aim {
            Aim::At(_) => Aim::At(self.at),
            Aim::Scale(_) => Aim::Scale(self.scale),
            Aim::Color(_) => Aim::Color(rgb(self.color)),
            Aim::Alpha(_) => Aim::Alpha(self.alpha),
            Aim::HoverColor(_) => Aim::HoverColor(rgb(self.hover)),
            Aim::HoverAlpha(_) => Aim::HoverAlpha(self.hover.map_or(1.0, |color| color[3])),
        }
    }

    /// Changes it at once.
    pub fn set(&mut self, aim: Aim) {
        let kind = std::mem::discriminant(&aim);
        self.changes.retain(|change| std::mem::discriminant(&change.to) != kind);
        self.put(aim);
    }

    fn put(&mut self, aim: Aim) {
        let over = |color: Option<Color>, [r, g, b]: [f32; 3]| {
            Some([r, g, b, color.map_or(1.0, |color| color[3])])
        };
        match aim {
            Aim::At(at) => self.at = at,
            Aim::Scale(scale) => self.scale = scale,
            Aim::Color(color) => self.color = over(self.color, color),
            Aim::Alpha(alpha) => self.alpha = alpha,
            Aim::HoverColor(color) => self.hover = over(self.hover, color),
            Aim::HoverAlpha(alpha) => {
                let [r, g, b, _] = self.hover.unwrap_or([1.0; 4]);
                self.hover = Some([r, g, b, alpha]);
            }
        }
    }

    /// Changes it over some milliseconds, from `time` on. A change of the same thing that is on its way ends
    /// where it is.
    pub fn change(&mut self, to: Aim, time: f64, lasts: f64) {
        let kind = std::mem::discriminant(&to);
        self.changes.retain(|change| std::mem::discriminant(&change.to) != kind);
        self.changes.push(Change { from: self.now(to), to, begins: time, lasts });
    }

    pub(crate) fn advance(&mut self, time: f64) {
        for change in std::mem::take(&mut self.changes) {
            let share =
                if change.lasts > 0.0 { (time - change.begins) / change.lasts } else { 1.0 };
            self.put(between(change.from, change.to, share.clamp(0.0, 1.0) as f32));
            if share < 1.0 {
                self.changes.push(change);
            }
        }
    }
}

/// Everything goes at an even speed, as in the original.
fn between(from: Aim, to: Aim, share: f32) -> Aim {
    fn mix<const N: usize>(a: [f32; N], b: [f32; N], share: f32) -> [f32; N] {
        // The end is reached to the last bit.
        std::array::from_fn(|n| if share < 1.0 { a[n] + (b[n] - a[n]) * share } else { b[n] })
    }
    match (from, to) {
        (Aim::At(a), Aim::At(b)) => Aim::At(mix(a, b, share)),
        (Aim::Scale(a), Aim::Scale(b)) => Aim::Scale(mix(a, b, share)),
        (Aim::Color(a), Aim::Color(b)) => Aim::Color(mix(a, b, share)),
        (Aim::HoverColor(a), Aim::HoverColor(b)) => Aim::HoverColor(mix(a, b, share)),
        (Aim::Alpha(a), Aim::Alpha(b)) => Aim::Alpha(mix([a], [b], share)[0]),
        (Aim::HoverAlpha(a), Aim::HoverAlpha(b)) => Aim::HoverAlpha(mix([a], [b], share)[0]),
        (_, to) => to,
    }
}
