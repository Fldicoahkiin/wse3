//! Turns a scene into resources and draws for the renderer.

use crate::{
    air::{Air, Waves},
    army,
    crowd::{Gathered, mix},
    day,
    detail::{Eye, Sight, pick},
    flames::{Added, Fire, Flames, Sprites},
    looks::Looks,
    place::{self, Levels, Placed, Static, WAVES},
    remade::FromPacks,
    resources::{self, Catalog, LoadReport, Loaded, MeshContent, Pace, Sphere, vertex},
    scene::{ItemChange, OtherMaterial, Person, Place, Prop, Scene},
    shades::{self, Caster, Keeper, Rule},
    sky, techniques,
    things::{self, Model, Things},
    visuals::{self, Visuals},
};
use anyhow::{Context, Result, ensure};
use glam::{Affine3A, Mat3A, Quat, Vec2, Vec3, Vec3A};
use openwarband_assets::{
    Clip, FaceCode, Library, Located, Outfit, Part, PieceKind, Side, Skeleton, When,
};
use openwarband_remaster::Packs;
use openwarband_render::{
    self as render, Affine, Camera, CrowdFrame, Draw, EVERY_LIGHT, Frame, JointRange, Light,
    LightKind, MaterialId, MemberId, MeshId, Over, PixelFormat, Previous, Renderer, Report, Shade,
    Shades, SkyMap, Stance, SunMapDesc, SunMapId, TargetId, TextureId, TextureSource, TextureUse,
};
use openwarband_table::Parameters;
use rayon::prelude::*;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque, hash_map::Entry},
    sync::Arc,
    time::{Duration, Instant},
};

/// Clips by name, for everyone who plays the same.
pub type Clips = HashMap<String, Arc<Clip>>;

/// How a person moves.
struct Motion {
    clip: Arc<Clip>,
    /// Position in the clip at a share of the sequence, by first and last.
    range: [f32; 2],
    seconds: f32,
}

/// A person in the scene, before anything is drawn.
pub struct Figure<'a> {
    pub outfit: Outfit<'a>,
    pub skeleton: &'a Skeleton,
    motion: Option<Motion>,
    progress: Option<f32>,
    ahead: f32,
    pub transform: Affine3A,
}

impl<'a> Figure<'a> {
    pub fn new(library: &'a Library, clips: &mut Clips, person: &Person) -> Result<Self> {
        let skin = match person.skin.as_str() {
            "" => &library.skins.first().context("the module has no skins")?.name,
            name => name,
        };
        let items: Vec<_> = person.items.iter().map(String::as_str).collect();
        let (outfit, skeleton, scale) = if person.horse {
            let pieces = library.saddle(items.first().context("a horse without an item")?)?;
            (Outfit { skin: library.skin(skin)?, pieces }, library.skeleton("skel_horse")?, 1.0)
        } else {
            let outfit = library.dress(skin, &items, person.face.map(FaceCode))?;
            let (skeleton, scale) = (library.skeleton(&outfit.skin.skeleton)?, outfit.skin.scale);
            (outfit, skeleton, scale)
        };
        let motion = match person.action.as_str() {
            "" => None,
            name => Some(motion(library, clips, skeleton, name, person.variant)?),
        };
        if let Some(progress) = person.progress {
            ensure!(progress.is_finite(), "progress of {} is not a number", person.action);
        }
        let transform = Affine3A::from_scale_rotation_translation(
            Vec3::splat(scale),
            Quat::from_rotation_z(person.heading.to_radians()),
            person.position.into(),
        );
        let Person { progress, ahead, .. } = *person;
        Ok(Self { outfit, skeleton, motion, progress, ahead, transform })
    }

    /// From the space of each bone to that of the model at a moment.
    pub fn pose(&self, time: f32) -> Vec<Affine3A> {
        match &self.motion {
            None => self.skeleton.pose(None, 0.0),
            Some(motion) => {
                let passed = || ((time + self.ahead) / motion.seconds).rem_euclid(1.0);
                let progress = self.progress.unwrap_or_else(passed);
                let [first, last] = motion.range;
                self.skeleton.pose(Some(&motion.clip), first + (last - first) * progress)
            }
        }
    }
}

fn motion(
    library: &Library,
    clips: &mut Clips,
    skeleton: &Skeleton,
    name: &str,
    variant: usize,
) -> Result<Motion> {
    let action = library.action(name)?;
    let sequence = action
        .sequences
        .get(variant)
        .with_context(|| format!("{} has {} variants", action.name, action.sequences.len()))?;
    let clip = match clips.get(&sequence.clip) {
        Some(clip) => clip.clone(),
        None => {
            let clip = Arc::new(library.clip(&sequence.clip)?);
            clips.insert(sequence.clip.clone(), clip.clone());
            clip
        }
    };
    ensure!(
        clip.rotations.len() == skeleton.bones.len(),
        "clip {} moves {} bones, skeleton {} has {}",
        sequence.clip,
        clip.rotations.len(),
        skeleton.name,
        skeleton.bones.len()
    );
    ensure!(sequence.seconds > 0.0, "{name} takes no time");
    let range = [sequence.time(0.0), sequence.time(1.0)];
    Ok(Motion { clip, range, seconds: sequence.seconds })
}

/// What a part of a person hangs from.
#[derive(Clone, Copy)]
pub(crate) enum Anchor {
    Skeleton,
    /// A place as seen from one of its bones.
    Bone(usize, Affine3A),
}

/// Something that a person wears or holds.
pub(crate) struct Piece {
    /// Levels of detail by number, with parts that are complete but for the transforms.
    pub levels: Vec<(usize, Vec<(Anchor, Draw)>)>,
    /// The place of its item in [`Person::items`].
    item: Option<usize>,
    /// It sits on his head, or is his head.
    head: bool,
    /// Materials of a pack, on which nothing is painted.
    unpainted: Vec<MaterialId>,
    when: When,
    /// He holds it, or it hangs on him, and it is no part of his clothes.
    is_extra: bool,
    /// It hangs on his body, in this group.
    group: Option<u8>,
    /// By [`number_of`].
    number: Option<u8>,
    /// The level of detail that it is always drawn at, or 0.
    pub level: u8,
    /// The graphics card puts it where it belongs, as long as that puts people together.
    pub on_card: bool,
}

/// Whether somebody holds or carries a piece, and does not wear it.
fn is_extra(kind: PieceKind) -> bool {
    matches!(kind, PieceKind::Held | PieceKind::Carried)
}

/// The number that scripts have for a piece of somebody, by `bmm_`. `place` is that of its item among his things.
pub fn number_of(kind: PieceKind, place: Option<usize>) -> Option<u8> {
    const HELD: u8 = 9;
    const CARRIED: u8 = 17;
    let place = place.and_then(|place| u8::try_from(place).ok()).filter(|place| *place < 4);
    Some(match kind {
        PieceKind::Head => 0,
        PieceKind::Beard => 1,
        PieceKind::Hair => 2,
        PieceKind::Helmet => 3,
        PieceKind::Body => 4,
        PieceKind::Foot(Side::Left) => 6,
        PieceKind::Foot(Side::Right) => 7,
        PieceKind::Hand(Side::Left) => 22,
        PieceKind::Hand(Side::Right) => 23,
        PieceKind::Held => HELD + place?,
        PieceKind::Carried => CARRIED + place?,
    })
}

/// Where somebody is whom others move, as large as he is, and how he stands there.
#[derive(Clone, Debug, Default)]
pub struct Stand {
    pub place: Affine3A,
    /// The poses between which he is, each with his bones as seen from `place`. A pose that stays for another picture
    /// is the same list and not one like it.
    pub poses: [Arc<Vec<Affine3A>>; 2],
    /// How far he has come from the one to the other.
    pub share: f32,
    /// Items that he does not hold now, by their places in [`Person::items`].
    pub put_away: Vec<usize>,
    /// How many are left of each of them, for what is shot or thrown.
    pub left: Vec<i32>,
    /// His head is not to be seen, with what he wears on it. The picture shows what he sees.
    pub headless: bool,
    /// A bit for each of his meshes that is not to be seen, by [`number_of`].
    pub hidden: u32,
    /// The level of detail that he is always drawn at, from 1 on, or 0.
    pub level: u8,
    /// The number of the horse that he rides, whose shadow shows him too.
    pub horse: Option<usize>,
    /// He is the player, or the horse of the player.
    pub is_player: bool,
}

impl Stand {
    /// Each of his bones as seen from his place.
    fn bones(&self) -> Vec<Affine3A> {
        let [from, to] = &self.poses;
        from.iter().zip(&**to).map(|(from, to)| between(from, to, self.share)).collect()
    }

    /// Whether the same things on him are to be seen as in another stand.
    fn shows_as(&self, other: &Self) -> bool {
        self.put_away == other.put_away
            && self.left == other.left
            && (self.headless, self.hidden) == (other.headless, other.hidden)
    }
}

/// Between two affine transforms that are close to each other.
fn between(from: &Affine3A, to: &Affine3A, share: f32) -> Affine3A {
    let mix = |a: Vec3A, b: Vec3A| a.lerp(b, share);
    let (a, b) = (&from.matrix3, &to.matrix3);
    let axes = [(a.x_axis, b.x_axis), (a.y_axis, b.y_axis), (a.z_axis, b.z_axis)];
    let [x, y, z] = axes.map(|(a, b)| mix(a, b));
    let matrix3 = Mat3A::from_cols(x, y, z);
    Affine3A { matrix3, translation: mix(from.translation, to.translation) }
}

/// The place of a person, and his bones as seen from there.
type Posed = (Affine3A, Vec<Affine3A>);

/// Where somebody else has put a person in the last picture and the one before. He is not seen without a place.
#[derive(Default)]
pub(crate) struct Given {
    pub now: Option<Stand>,
    pub before: Option<Stand>,
    /// Names of the poses of `now`, and how many there have been.
    pub names: [u64; 2],
    named: u64,
    /// A bit for each of his pieces that is not to be seen now, as long as it is known.
    pub hidden: Option<u64>,
}

impl Given {
    /// How far he had come from the first pose of `now` to the second one in the picture before.
    pub fn share_before(&self) -> f32 {
        let (Some(now), Some(before)) = (&self.now, &self.before) else {
            return self.now.as_ref().map_or(0.0, |now| now.share);
        };
        let is_same = |n: usize| Arc::ptr_eq(&now.poses[n], &before.poses[n]);
        match () {
            () if is_same(0) && is_same(1) => before.share,
            // He has come to the end of the way to the one where this one begins.
            () => 0.0,
        }
    }

    /// Takes the next place, for somebody with so many bones. One with another number of them does not fit him.
    /// `stand` changes the one from before the last picture into the next one, unless there is none.
    fn take(&mut self, stand: impl FnOnce(&mut Stand) -> bool, bones: usize) {
        let mut next = self.before.take().unwrap_or_default();
        let fits = stand(&mut next) && next.poses.iter().all(|pose| pose.len() == bones);
        self.before = std::mem::replace(&mut self.now, fits.then_some(next));
        let Some(now) = &self.now else { return };
        if self.before.as_ref().is_none_or(|before| !now.shows_as(before)) {
            self.hidden = None;
        }
        // As long as `before` holds its poses, no other ones can be at the same place in the memory.
        let old = self.before.as_ref().map(|before| before.poses.each_ref().map(Arc::as_ptr));
        let old = old.map(|poses| [(poses[0], self.names[0]), (poses[1], self.names[1])]);
        let mut name = |pose| {
            let known = old.iter().flatten().find(|(own, _)| *own == pose);
            known.map(|(_, name)| *name).unwrap_or_else(|| {
                self.named += 1;
                self.named
            })
        };
        let [from, to] = now.poses.each_ref().map(Arc::as_ptr);
        let first = name(from);
        self.names = [first, if to == from { first } else { name(to) }];
    }
}

/// A person with everything on.
pub(crate) struct Dressed<'a> {
    pub figure: Figure<'a>,
    pub pieces: Vec<Piece>,
    /// Who is moved by somebody else, and not by the action of the scene.
    pub given: Option<Given>,
    /// Who he is among those whom the graphics card puts together.
    pub member: Option<MemberId>,
    /// It does so with everything on him.
    pub is_whole: bool,
    /// See [`Person::puts_away`].
    puts_away: bool,
    /// The number that somebody else has given him, and those of his items.
    number: usize,
    places: Vec<usize>,
}

impl Dressed<'_> {
    /// Whether the processor puts him where he belongs, or at least something on him. `on_card` is set while the
    /// graphics card does so for all whom it can.
    fn is_by_hand(&self, on_card: bool) -> bool {
        let is_away = self.given.as_ref().is_some_and(|given| given.now.is_none());
        !is_away && !(on_card && self.is_whole)
    }

    /// How many joints he has in a picture.
    fn joints(&self, on_card: bool) -> u32 {
        if self.is_by_hand(on_card) { self.figure.skeleton.bones.len() as u32 } else { 0 }
    }

    /// What he has on him now at this level of detail, piece by piece.
    fn wears(
        &self,
        eye: Option<Eye>,
        place: &Affine3A,
        in_shadow: bool,
    ) -> impl Iterator<Item = (&Piece, &[(Anchor, Draw)])> {
        let forced = self.given.as_ref().and_then(|given| Some(given.now.as_ref()?.level));
        let forced = forced.unwrap_or(0);
        self.pieces.iter().filter(move |piece| !self.hides(piece, in_shadow)).filter_map(
            move |piece| {
                let forced = if piece.level > 0 { piece.level } else { forced };
                Some((piece, level(&piece.levels, eye, forced, place)?))
            },
        )
    }

    /// Gives one of his items this material. `item` is its place in [`Person::items`].
    fn wear(&mut self, item: usize, material: MaterialId) {
        for piece in self.pieces.iter_mut().filter(|piece| piece.item == Some(item)) {
            let Piece { levels, unpainted, .. } = piece;
            let parts = levels.iter_mut().flat_map(|(_, parts)| parts);
            let painted = parts.filter(|(_, draw)| !unpainted.contains(&draw.material));
            painted.for_each(|(_, draw)| draw.material = material);
        }
    }

    /// The meshes and the materials of all that he has.
    fn parts(&self) -> impl Iterator<Item = (MeshId, MaterialId)> {
        let levels = self.pieces.iter().flat_map(|piece| &piece.levels);
        levels.flat_map(|(_, parts)| parts).map(|(_, draw)| (draw.mesh, draw.material))
    }

    fn at(anchor: Anchor, (place, bones): &Posed) -> Affine3A {
        match anchor {
            Anchor::Skeleton => *place,
            Anchor::Bone(bone, offset) => *place * bones[bone] * offset,
        }
    }

    /// Whether something that he has is not to be seen now, such as a sword that he does not hold, or the one at
    /// his belt while he holds it. Whoever only stands there holds everything. His shadow shows the head that he himself
    /// does not see.
    pub fn hides(&self, piece: &Piece, in_shadow: bool) -> bool {
        let now = self.given.as_ref().and_then(|given| given.now.as_ref());
        let held = |item: usize| match now {
            Some(now) => !now.put_away.contains(&item),
            None => !self.puts_away,
        };
        let left =
            |item: usize| now.and_then(|now| now.left.get(item)).copied().unwrap_or(i32::MAX);
        // Whoever sees through his own eyes does not see what hangs on him.
        let is_blind = now.is_some_and(|now| now.headless) && !in_shadow;
        if is_blind && (piece.head || piece.group.is_some()) {
            return true;
        }
        if let (Some(now), Some(number)) = (now, piece.number)
            && now.hidden & 1 << number != 0
        {
            return true;
        }
        let Some(item) = piece.item else { return false };
        let is_behind = |other: &Piece| {
            let another = other.item.filter(|other| *other > item && !held(*other));
            another.is_some() && other.group == piece.group
        };
        !piece.when.is_now(held(item), left(item))
            || piece.group.is_some() && !held(item) && self.pieces.iter().any(is_behind)
    }

    /// Notes which of his pieces are not to be seen, unless that is known.
    fn note_hidden(&mut self) {
        if self.member.is_none() || self.given.as_ref().is_none_or(|own| own.hidden.is_some()) {
            return;
        }
        let hidden = (0..).zip(&self.pieces).filter(|(_, piece)| self.hides(piece, false));
        let hidden = hidden.fold(0, |all, (bit, _): (u32, _)| all | 1 << bit);
        self.given.iter_mut().for_each(|given| given.hidden = Some(hidden));
    }

    /// Where he is, and how, in the picture and in the one before. Nothing if he is not to be seen.
    fn stands(&self, time: f32, before: Option<f32>) -> Option<(Posed, Option<Posed>)> {
        let given = |stand: &Stand| (stand.place, stand.bones());
        match &self.given {
            None => {
                let at = |time: f32| (self.figure.transform, self.figure.pose(time));
                Some((at(time), before.map(at)))
            }
            Some(Given { now, before: was, .. }) => {
                let now = now.as_ref()?;
                let was = before.map(|_| given(was.as_ref().unwrap_or(now)));
                Some((given(now), was))
            }
        }
    }
}

/// The parameter for how much of people and things is seen from afar.
const DETAIL: &str = "picture.character_detail";
/// How many times as many texels as the player has chosen the map of the sun has along its edge. WSE2 takes up to twice as
/// many, by the size of the scene.
const FINER: u32 = 2;
/// Texels along the edge of a map that every graphics card can have.
const MOST_TEXELS: u32 = 8192;
/// Texels over which the edge of a shadow of the scene fades, `fSoftShadowWidth` of WSE2.
const SOFT: f32 = 1.2;
/// Metres above the highest ground that what stands there may reach.
const TALL: f32 = 20.0;

/// What the player has chosen about shadows.
#[derive(Clone, Copy, Debug)]
struct Shadows {
    /// The scene throws some, and people do.
    scene: bool,
    people: bool,
    rule: Rule,
    /// Texels along the edge of the map of the scene.
    size: u32,
    /// Everything throws one, on everything, and it is drawn anew for each picture.
    everybody: bool,
}

impl Shadows {
    fn of(parameters: &Parameters) -> Self {
        let value = |name: &str| parameters.value(name);
        Self {
            scene: value("shadows.scene") > 0.5,
            people: value("shadows.people") > 0.5,
            rule: Rule {
                detail: value("shadows.people_detail") as f32,
                rate: value("shadows.people_rate") as f32,
            },
            size: value("shadows.scene_size") as u32,
            everybody: value("shadows.everybody") > 0.5,
        }
    }
}

/// People whom one core takes at a time.
const SQUAD: usize = 64;
/// Pictures of moving water that are shown each second. No source says how many the original shows.
const WAVES_A_SECOND: f32 = 15.0;

/// Everything in a scene, before it is on a renderer. Handles are positions in the catalog.
pub struct Content<'a> {
    pub catalog: Catalog<'a>,
    /// Those of the scene, and those whom somebody else has brought. Whoever goes leaves his place to the last one.
    people: Vec<Dressed<'a>>,
    /// What can fly, and each of those that do.
    missiles: Vec<Levels>,
    /// Where each is, and where it was in the picture before if that is known.
    flying: Vec<(usize, Affine3A, Option<Affine3A>)>,
    pub(crate) things: Things,
    clips: Clips,
    statics: Vec<Static>,
    /// Lights that belong to things in the scene.
    lights: Vec<Light>,
    /// For each of `statics` the lamp that shines brightest on it, as a position in the lights of the
    /// stage.
    lamps: Vec<u32>,
    flames: Flames,
    pub place: Option<Placed>,
    /// The texture for the shadows of people who are far away.
    sheet: Option<TextureId>,
    air: Air,
    swell: Swell,
}

/// Meshes that water is made of while it has waves, and those that are on the renderer.
#[derive(Default)]
struct Swell {
    /// A strip for each width, as a power of two metres.
    strips: BTreeMap<i32, MeshId>,
    /// What goes on beyond them.
    rest: Option<MeshId>,
    ready: HashSet<MeshId>,
}

/// What is drawn at one moment from one place.
#[derive(Default)]
pub struct Moment {
    pub draws: Vec<Draw>,
    /// So many of the draws, from the first one on, never move.
    pub still: usize,
    /// The one lamp that shines on each of the first draws, as in [`Frame::only_light`].
    pub only_light: Vec<u32>,
    pub joints: Vec<Affine>,
    /// Where the same draws and joints were in the frame before, if there was one.
    pub transforms_before: Vec<Affine>,
    pub joints_before: Vec<Affine>,
    /// Those whom the graphics card puts together.
    pub(crate) crowd: Gathered,
    /// The shadows of people.
    cast: Cast,
}

/// Something that is neither of the scene nor one of its people, and has a shadow as they do.
#[derive(Clone, Copy, Debug)]
pub struct Other<'o> {
    /// Nothing else has it, for as long as this is there.
    pub name: u64,
    /// Where it is, and where it was in the moment before.
    pub place: Vec3,
    pub before: Vec3,
    /// What it is made of, as the renderer has it, with its joints. In the draws they count from `first`.
    pub draws: &'o [Draw],
    pub joints: &'o [Affine],
    pub first: u32,
}

/// What the choice of shadows looks at. It stands apart from everything else about somebody, which takes longer to read.
#[derive(Clone, Copy)]
struct Unit {
    /// That of the mission for him, or the one behind the last.
    number: u32,
    horse: u32,
    is_player: bool,
    place: Vec3,
    before: Vec3,
}

/// The shadows of people at a moment, and what they are made of.
#[derive(Clone, Default)]
struct Cast {
    list: Vec<Shade>,
    /// For each of them how far he has come since the moment before.
    moved: Vec<Vec3>,
    draws: Vec<Draw>,
    joints: Vec<Affine>,
    sheet: Option<TextureId>,
    /// The first draw of the moment that belongs to people, and the one behind the last.
    people: [u32; 2],
}

impl Cast {
    fn shades<'c>(&'c self, list: &'c [Shade]) -> Option<Shades<'c>> {
        (!list.is_empty()).then_some(Shades {
            list,
            draws: &self.draws,
            joints: &self.joints,
            sheet: self.sheet,
            outline: shades::MAN,
            edge: shades::EDGE,
            taps: shades::TAPS,
            people: self.people,
        })
    }
}

/// A moment on the way from the one before.
#[derive(Default)]
pub struct Between {
    pub draws: Vec<Draw>,
    pub joints: Vec<Affine>,
    /// Where the same draws and joints were in the picture before.
    pub transforms_before: Vec<Affine>,
    pub joints_before: Vec<Affine>,
    stances: Vec<Stance>,
    shades: Vec<Shade>,
}

impl Moment {
    /// Lets go of what others could still use, before somebody gets its lists for another moment.
    pub fn let_go(&mut self) {
        self.crowd.clear();
    }

    /// What there is to see so much of the way from the moment before to this one, if the picture before was at the second
    /// share. That one is below 0 if it showed something before that moment.
    pub fn between(&self, [now, was]: [f32; 2], out: &mut Between) {
        let Between { draws, joints, transforms_before, joints_before, stances, shades } = out;
        draws.clone_from(&self.draws);
        transforms_before.clear();
        transforms_before.extend(self.draws.iter().map(|draw| draw.transform));
        // Without a picture before, everything stands where it is.
        let knows = self.transforms_before.len() == self.draws.len();
        let moving = if knows { self.still..self.draws.len() } else { 0..0 };
        let from = &self.transforms_before[moving.clone()];
        let all = draws[moving.clone()].iter_mut().zip(&mut transforms_before[moving]);
        for ((draw, before), from) in all.zip(from) {
            let to = draw.transform;
            (draw.transform, *before) = (mix(from, &to, now), mix(from, &to, was));
        }
        let from = |n: usize| self.joints_before.get(n).unwrap_or(&self.joints[n]);
        let places =
            |share: f32| self.joints.iter().enumerate().map(move |(n, to)| mix(from(n), to, share));
        joints.clear();
        joints.extend(places(now));
        joints_before.clear();
        joints_before.extend(places(was));
        self.crowd.between([now, was], stances);
        shades.clone_from(&self.cast.list);
        for (shade, moved) in shades.iter_mut().zip(&self.cast.moved) {
            shade.place -= *moved * (1.0 - now);
        }
    }

    /// The shadows of people.
    pub fn shades(&self) -> Option<Shades<'_>> {
        self.cast.shades(&self.cast.list)
    }

    /// The same on the way from the moment before.
    pub fn shades_between<'m>(&'m self, between: &'m Between) -> Option<Shades<'m>> {
        self.cast.shades(&between.shades)
    }

    /// The same of those whom the graphics card puts together.
    pub fn crowd_between<'m>(&'m self, between: &'m Between) -> Option<CrowdFrame<'m>> {
        self.crowd().map(|crowd| CrowdFrame { stances: &between.stances, ..crowd })
    }

    /// Those whom the graphics card puts together.
    pub fn crowd(&self) -> Option<CrowdFrame<'_>> {
        self.crowd.frame()
    }
}

fn plain(mesh: MeshId, material: MaterialId) -> Draw {
    Draw {
        mesh,
        material,
        transform: Affine::IDENTITY,
        color: [1.0; 4],
        joints: JointRange::default(),
        uv_offset: [0.0; 2],
    }
}

fn linear(color: u32) -> [f32; 4] {
    let channel = |shift: u32| {
        let c = (color >> shift & 255) as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    [channel(16), channel(8), channel(0), 1.0]
}

/// How far the water goes to each side of the middle of a scene, as wide as the hills around it.
fn reach(size: Vec2) -> f32 {
    3.0 * size.length()
}

impl Swell {
    /// Notes which of its meshes are on the renderer by now.
    fn look(&mut self, loaded: &Loaded) {
        let all = self.strips.values().chain(&self.rest);
        self.ready.extend(all.filter(|mesh| loaded.has_mesh(**mesh)));
    }
}

impl<'a> Content<'a> {
    pub fn new(library: &'a Library, scene: &Scene) -> Result<Self> {
        Self::with(library, Packs::default(), scene)
    }

    /// One that takes what packs have before what the game has.
    pub fn with(library: &'a Library, packs: Packs, scene: &Scene) -> Result<Self> {
        let mut content = Self {
            catalog: Catalog::with(library, packs),
            people: vec![],
            missiles: vec![],
            flying: vec![],
            things: Things::default(),
            clips: Clips::new(),
            statics: vec![],
            lights: vec![],
            lamps: vec![],
            flames: Flames::default(),
            place: None,
            sheet: None,
            air: Air::default(),
            swell: Swell::default(),
        };
        if scene.floor > 0.0 && scene.place.is_none() {
            content.statics.push(place::floor(&mut content.catalog, scene.floor));
        }
        if let Some(wanted) = &scene.place {
            let mut placed = place::put_up(&mut content.catalog, wanted)?;
            content.statics.append(&mut placed.statics);
            content.lights.append(&mut placed.lights);
            let (flames, burn) = Flames::new(&mut content.catalog, &placed.sources)?;
            placed.report.particles_drawn = burn as u32;
            content.flames = flames;
            content.place = Some(placed);
            let sheet =
                library.any_material(shades::SHEET_MATERIAL).and_then(|own| own.diffuse.as_ref());
            let sheet = sheet.map(|name| content.catalog.texture(name, TextureUse::Data));
            content.sheet = sheet.transpose()?.flatten();
            content.blow(wanted.air);
        }
        for prop in &scene.props {
            content.prop(prop)?;
        }
        if let Some(wanted) = &scene.army {
            let soldiers = army::muster(library, content.place.as_ref(), wanted)?;
            for soldier in &soldiers {
                content.person(soldier).with_context(|| format!("{soldier:?}"))?;
            }
        }
        for (i, person) in scene.people.iter().enumerate() {
            content.person(person).with_context(|| format!("person {i}"))?;
        }
        Ok(content)
    }

    /// What packs have in place of things of the game, as far as it is known before anything is loaded.
    pub fn remade(&self) -> &FromPacks {
        &self.catalog.remade.report
    }

    /// Finds the lamp for each static thing. In the lights of the stage they begin at `first`.
    fn choose_lamps(&mut self, first: u32) {
        let bright = |light: &Light, place: Vec3| {
            let most = light.color.into_iter().fold(0.0, f32::max);
            most / place.distance_squared(light.place.into()).max(1e-4)
        };
        let lamps = &self.lights;
        let choose = |object: &Static| {
            let place = object.place.translation.into();
            let shines = lamps.iter().enumerate().map(|(i, lamp)| (i, bright(lamp, place)));
            let best = shines.max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
            best.map_or(EVERY_LIGHT, |(i, _)| first + i as u32)
        };
        self.lamps = self.statics.iter().map(choose).collect();
    }

    fn prop(&mut self, prop: &Prop) -> Result<()> {
        let turn = Quat::from_rotation_z(prop.heading.to_radians());
        let place = Affine3A::from_rotation_translation(turn, prop.position.into());
        let mut parts = vec![];
        for mesh in self.catalog.library.meshes(&prop.mesh)? {
            let part = Part::plain(mesh);
            let material = self.catalog.material(mesh, &mesh.mesh.material, false)?;
            parts.push((self.catalog.mesh(&part), material));
        }
        self.statics.push(Static::plain(place, parts));
        Ok(())
    }

    /// Dresses somebody who stands as his action says.
    pub fn person(&mut self, person: &Person) -> Result<()> {
        let dressed = self.dress(person, &[])?;
        self.people.push(dressed);
        Ok(())
    }

    /// `places` are those of his items among his things, as somebody else counts them.
    fn dress(&mut self, person: &Person, places: &[usize]) -> Result<Dressed<'a>> {
        let figure = Figure::new(self.catalog.library, &mut self.clips, person)?;
        let mut pieces = vec![];
        // The first one is known when all are drawn.
        let joints = JointRange { first: 0, count: figure.skeleton.bones.len() as u32 };
        for piece in &figure.outfit.pieces {
            let change = piece.item.and_then(|item| person.changes.get(item));
            let place = piece.item.and_then(|item| places.get(item)).copied();
            let number = number_of(piece.kind, place);
            let frame = person.frames.iter().find(|(own, _)| Some(*own) == number);
            let is_plain =
                frame.is_none() && change.is_none_or(|own| *own == ItemChange::default());
            if is_plain && let Some(remade) = self.remade_piece(piece, figure.skeleton, joints)? {
                pieces.push(Piece { number, ..remade });
                continue;
            }
            let extra = self.extra_parts(person, piece, change)?;
            let mut levels = vec![];
            for (level, parts) in &piece.levels {
                let mut drawn = vec![];
                let more = extra.iter().filter(|(own, _)| own == level);
                let more = more.map(|(_, part)| (None, part));
                for (which, part) in (0..).map(Some).zip(parts).chain(more) {
                    let other = change.zip(which).and_then(|(change, which)| {
                        let fits = |own: &&OtherMaterial| {
                            own.part.is_none_or(|part| part == which)
                                && (own.levels[0]..own.levels[1]).contains(level)
                        };
                        change.materials.iter().rfind(fits)
                    });
                    let usual = part.material.as_deref().unwrap_or(&part.mesh.mesh.material);
                    let material = match other {
                        Some(other) => {
                            // One that is not there is the one of this name, as in the original.
                            let names = [other.material.as_str(), "default"];
                            let is_there = |name: &&str| {
                                self.catalog.library.material(part.mesh, name).is_ok()
                            };
                            names.into_iter().find(is_there).unwrap_or(usual)
                        }
                        None => usual,
                    };
                    let material = self.catalog.material(part.mesh, material, true)?;
                    let mesh = match frame {
                        Some((_, wanted)) => self.catalog.mesh(&at_frame(part, *wanted)),
                        None => self.catalog.mesh(part),
                    };
                    let mut draw = plain(mesh, material);
                    let color = change.zip(which).and_then(|(change, which)| {
                        change.colors.iter().rfind(|(part, _)| *part == which)
                    });
                    draw.color = linear(color.map_or(part.color, |(_, color)| *color));
                    let anchor = match part.bone {
                        Some(name) => {
                            let bone = figure.skeleton.bone(name);
                            let bone = bone.with_context(|| format!("no bone named {name}"))?;
                            Anchor::Bone(bone, part.offset)
                        }
                        None => {
                            draw.joints = joints;
                            Anchor::Skeleton
                        }
                    };
                    drawn.push((anchor, draw));
                }
                levels.push((*level, drawn));
            }
            let (item, head) = (piece.item, piece.head);
            let (when, group) = (piece.when, piece.group);
            let (unpainted, level) = (vec![], change.map_or(0, |change| change.level));
            pieces.push(Piece {
                levels,
                item,
                head,
                unpainted,
                when,
                is_extra: is_extra(piece.kind),
                group,
                number,
                level,
                on_card: false,
            });
        }
        let puts_away = person.puts_away;
        Ok(Dressed {
            figure,
            pieces,
            given: None,
            member: None,
            is_whole: false,
            puts_away,
            number: 0,
            places: vec![],
        })
    }

    /// What a pack has in place of something that somebody wears or holds.
    fn remade_piece(
        &mut self,
        piece: &openwarband_assets::Piece,
        skeleton: &Skeleton,
        joints: JointRange,
    ) -> Result<Option<Piece>> {
        let Some(part) = worn(piece) else { return Ok(None) };
        let Some(levels) = self.catalog.remade_worn(&piece.name, part.frame) else {
            return Ok(None);
        };
        let anchor = match part.bone {
            None => Anchor::Skeleton,
            Some(name) => {
                let bone = skeleton.bone(name).with_context(|| format!("no bone named {name}"))?;
                Anchor::Bone(bone, part.offset)
            }
        };
        let joints = if part.bone.is_none() { joints } else { JointRange::default() };
        let draw = |(mesh, material)| {
            (anchor, Draw { joints, color: linear(part.color), ..plain(mesh, material) })
        };
        let all = levels.iter().flat_map(|(_, parts)| parts).map(|(_, material)| *material);
        let unpainted = all.filter(|material| self.catalog.is_of_pack(*material)).collect();
        let levels = levels.into_iter();
        let levels = levels.map(|(n, parts)| (n, parts.into_iter().map(draw).collect())).collect();
        let (item, head) = (piece.item, piece.head);
        let (when, group) = (piece.when, piece.group);
        let (number, level, on_card) = (None, 0, false);
        let is_extra = is_extra(piece.kind);
        Ok(Some(Piece {
            levels,
            item,
            head,
            unpainted,
            when,
            is_extra,
            group,
            number,
            level,
            on_card,
        }))
    }

    /// The meshes that an item has besides its own, where its own mesh is seen and not its sheath, each with its
    /// level of detail.
    fn extra_parts(
        &self,
        person: &Person,
        piece: &openwarband_assets::Piece<'a>,
        change: Option<&ItemChange>,
    ) -> Result<Vec<(usize, Part<'a>)>> {
        let Some((change, item)) = change.zip(piece.item) else { return Ok(vec![]) };
        let library = self.catalog.library;
        let is_own = library.item(&person.items[item]).is_ok_and(|item| item.mesh == piece.name);
        let first = piece.levels.first().and_then(|(_, parts)| parts.first());
        let Some(first) = first.filter(|_| is_own) else { return Ok(vec![]) };
        let mut all = vec![];
        for extra in &change.more {
            // One that is not there is left out.
            let Ok(levels) = library.levels(&extra.mesh) else { continue };
            let part = |mesh: Located<'a>| {
                let has = |name: &&String| library.material(mesh, name).is_ok();
                Part {
                    bone: first.bone.filter(|_| !mesh.mesh.skinned),
                    offset: first.offset,
                    material: extra.material.as_ref().filter(has).cloned(),
                    color: extra.color.unwrap_or(u32::MAX),
                    ..Part::plain(mesh)
                }
            };
            let parts = levels.into_iter();
            let parts =
                parts.flat_map(|(level, meshes)| meshes.into_iter().map(move |m| (level, m)));
            let wanted = extra.levels[0]..extra.levels[1];
            let parts = parts.filter(|(level, _)| wanted.contains(level));
            all.extend(parts.map(|(level, mesh)| (level, part(mesh))));
        }
        Ok(all)
    }

    /// Whether what a pack has in place of an item that flies is still being read. It is asked for again until it is
    /// there.
    fn is_fetching_missile(&mut self, item: &str) -> bool {
        let library = self.catalog.library;
        let flying = library.item(item).ok().map(|item| (item.flying.as_str(), None));
        self.catalog.is_fetching(flying)
    }

    /// Gets what packs have for somebody, which threads beside the picture read, and fits it to him, one thing after
    /// the other, for as long as there is time. True once he has everything, so that dressing him takes no longer than
    /// without packs. Until then it is asked for again.
    fn fit(&mut self, person: &Person, until: Instant) -> Result<bool> {
        if self.catalog.remade.packs.is_empty() {
            return Ok(true);
        }
        let library = self.catalog.library;
        let figure = Figure::new(library, &mut self.clips, person)?;
        let pieces = figure.outfit.pieces.iter();
        let worn_by_him = pieces.map(|piece| {
            let part = worn(piece);
            (piece.name.as_str(), part.map(|part| part.frame))
        });
        let items = person.items.iter().filter_map(|item| library.item(item).ok());
        let flying = items.map(|item| (item.flying.as_str(), None));
        if self.catalog.is_fetching(worn_by_him.chain(flying)) {
            return Ok(false);
        }
        for piece in &figure.outfit.pieces {
            if Instant::now() >= until {
                return Ok(false);
            }
            if let Some(part) = worn(piece) {
                self.catalog.remade_worn(&piece.name, part.frame);
            }
        }
        Ok(true)
    }

    /// The meshes of items, as they are worn, held and thrown.
    fn meshes_of<'i>(&self, items: impl IntoIterator<Item = &'i str>) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for item in items.into_iter().filter_map(|item| self.catalog.library.item(item).ok()) {
            // Boots and gloves have one for each side.
            let left = item.mesh.strip_suffix(['l', 'L']).map(|base| format!("{base}R"));
            out.extend(left);
            out.extend([item.mesh.clone(), item.flying.clone()]);
            out.extend(item.sheath.clone());
        }
        out
    }

    /// Reads what packs have in place of these items, before anybody is dressed in them.
    pub fn read_ahead<'i>(&mut self, items: impl IntoIterator<Item = &'i str>) {
        let meshes = self.meshes_of(items);
        self.catalog.look_ahead(&meshes.iter().map(String::as_str).collect());
    }

    /// What there is to draw. `spheres` belong to the meshes of the catalog. Without an eye, everything has its finest
    /// level.
    pub fn moment(&self, time: f32, before: Option<f32>, view: Option<(Eye, &[Sphere])>) -> Moment {
        self.moment_in(Moment::default(), (time, before), view, false)
    }

    #[cfg(test)]
    pub(crate) fn people_on_card(&self) -> usize {
        self.people.iter().filter(|person| person.member.is_some()).count()
    }

    /// The same in the lists of another moment that nobody needs any more. Those of a crowd are large, and the system
    /// takes its time to give out so much memory for each picture. With `on_card`, those whom the graphics card puts
    /// together are not among the draws.
    fn moment_in(
        &self,
        mut moment: Moment,
        (time, before): (f32, Option<f32>),
        view: Option<(Eye, &[Sphere])>,
        on_card: bool,
    ) -> Moment {
        moment.draws.clear();
        moment.only_light.clear();
        moment.transforms_before.clear();
        let eye = view.map(|(eye, _)| eye);
        moment.crowd.gather(if on_card { &self.people } else { &[] }, eye);
        let waves = self.place.as_ref().map_or(&[][..], |place| &place.waves);
        let wave = (time.max(0.0) * WAVES_A_SECOND) as usize % waves.len().max(1);
        let wave = waves.get(wave).copied().unwrap_or(MaterialId(0));
        let water = self.strips(wave, view.map(|(eye, _)| eye.position), time, before);
        let mut moving = vec![];
        let all = std::iter::repeat(&EVERY_LIGHT);
        for (object, &lamp) in self.statics.iter().zip(self.lamps.iter().chain(all)) {
            if object.thing.is_some_and(|thing| self.things.hidden.contains(&thing)) {
                continue;
            }
            let Some(parts) = level(&object.levels, eye, 0, &object.place) else { continue };
            let transform = object.place.into();
            for &(mesh, material) in parts {
                let is_water = waves.first() == Some(&material);
                if is_water && water.is_some() {
                    continue;
                }
                let material = if is_water { wave } else { material };
                let one = self.catalog.one_lamp.contains(&material);
                let light = if one { lamp } else { EVERY_LIGHT };
                if let Some((wind, sways)) = self.air.wind.zip(object.sways.as_ref()) {
                    let height = view.map_or(1.0, |(_, spheres)| {
                        let sphere = spheres[mesh.0 as usize];
                        let top = object.place.transform_point3(sphere.center);
                        top.z + sphere.radius * object.place.matrix3.z_axis.length() - sways.foot.z
                    });
                    let at = |time: f32| {
                        let push = wind.push(sways, self.air.toward, time, height);
                        Affine::from(push * object.place)
                    };
                    let draw = Draw { transform: at(time), ..plain(mesh, material) };
                    moving.push((draw, light, before.map(at)));
                    continue;
                }
                moment.draws.push(Draw { transform, ..plain(mesh, material) });
                moment.only_light.push(light);
            }
        }
        moment.still = moment.draws.len();
        // Where things that are on the move were before.
        let mut came: Vec<(usize, Affine)> = vec![];
        for (model, place, forced, from) in &self.things.shown {
            let levels = &self.things.levels[*model];
            let Some(parts) = level(levels, eye, *forced, place) else { continue };
            for &(mesh, material) in parts {
                came.extend(from.map(|from| (moment.draws.len(), from.into())));
                moment.draws.push(Draw { transform: (*place).into(), ..plain(mesh, material) });
                moment.only_light.push(EVERY_LIGHT);
            }
        }
        if before.is_some() {
            moment.transforms_before.extend(moment.draws.iter().map(|draw| draw.transform));
            came.into_iter().for_each(|(at, from)| moment.transforms_before[at] = from);
        }
        moving.extend(water.into_iter().flatten().map(|(draw, was)| (draw, EVERY_LIGHT, was)));
        for (draw, light, was) in moving {
            moment.draws.push(draw);
            moment.only_light.push(light);
            moment.transforms_before.extend(was);
        }
        let begun = moment.draws.len() as u32;
        self.gather(&mut moment, (time, before), eye, on_card);
        moment.cast.people = [begun, moment.draws.len() as u32];
        for (kind, place, from) in &self.flying {
            let parts = self.missiles.get(*kind).and_then(|levels| level(levels, eye, 0, place));
            for &(mesh, material) in parts.into_iter().flatten() {
                moment.draws.push(Draw { transform: (*place).into(), ..plain(mesh, material) });
                // They are too thin and too fast for anybody to see where they were before, unless somebody asks.
                let from = from.unwrap_or(*place);
                moment.transforms_before.extend(before.map(|_| Affine::from(from)));
            }
        }
        moment
    }

    /// Adds the people whom the processor puts where they belong. Each core takes some of them at a time.
    fn gather(
        &self,
        moment: &mut Moment,
        (time, before): (f32, Option<f32>),
        eye: Option<Eye>,
        on_card: bool,
    ) {
        let joints = |squad: &[Dressed]| squad.iter().map(|own| own.joints(on_card)).sum::<u32>();
        let counts: Vec<usize> =
            self.people.par_chunks(SQUAD).map(|squad| joints(squad) as usize).collect();
        let all = counts.iter().sum();
        // What is there from the picture before is written over.
        moment.joints.resize(all, Affine::IDENTITY);
        moment.joints_before.resize(if before.is_some() { all } else { 0 }, Affine::IDENTITY);
        let joints = shares(&mut moment.joints, counts.iter().copied());
        let past = shares(&mut moment.joints_before, counts.iter().copied());
        let first = counts.iter().scan(0, |next, count| {
            let first = *next;
            *next += *count as u32;
            Some(first)
        });
        let squads: Vec<_> = self.people.chunks(SQUAD).zip(first).zip(joints.zip(past)).collect();
        let find =
            |((squad, first), joints)| crowd((squad, on_card), first, joints, (time, before), eye);
        let found: Vec<(Vec<Draw>, Vec<Affine>)> = squads.into_par_iter().map(find).collect();
        let lengths = || found.iter().map(|(draws, _)| draws.len());
        let (begun, all) = (moment.draws.len(), lengths().sum::<usize>());
        moment.draws.resize(begun + all, plain(MeshId(0), MaterialId(0)));
        let draws = shares(&mut moment.draws[begun..], lengths());
        let begun = moment.transforms_before.len();
        let all = if before.is_some() { all } else { 0 };
        moment.transforms_before.resize(begun + all, Affine::IDENTITY);
        let past = shares(&mut moment.transforms_before[begun..], lengths());
        let squads: Vec<_> = found.iter().zip(draws.zip(past)).collect();
        squads.into_par_iter().for_each(|((draws, transforms), (to, past))| {
            to.copy_from_slice(draws);
            past.copy_from_slice(transforms);
        });
    }

    /// The pieces that water with waves is made of around an eye, each with where it was before. Nothing for
    /// level water, and until the renderer has the meshes.
    fn strips(
        &self,
        material: MaterialId,
        eye: Option<Vec3>,
        time: f32,
        before: Option<f32>,
    ) -> Option<Vec<(Draw, Option<Affine>)>> {
        let (eye, (waves, [strip, rest])) = (eye?, self.waves()?);
        let place = self.place.as_ref()?;
        let (level, size) = (place.water?, place.heights.as_ref()?.size());
        let at = |time: f32| {
            let lies = (level, size / 2.0, reach(size));
            waves.strips(lies, (eye, self.air.toward), time, WAVES)
        };
        let was = before.map(at);
        let all = at(time).into_iter().enumerate().map(|(n, own)| {
            let was = was.as_ref().and_then(|was| was.get(n)).map(|was| was.place.into());
            let mesh = if own.is_rest { rest } else { strip };
            let (transform, uv_offset) = (own.place.into(), own.uv_offset);
            (Draw { transform, uv_offset, ..plain(mesh, material) }, was)
        });
        Some(all.collect())
    }

    /// The light on the waves at a moment.
    fn swell_at(&self, time: f32) -> render::Swell {
        let waves = self.waves();
        waves.map_or_else(Default::default, |(waves, _)| waves.swell(self.air.toward, time))
    }

    /// The waves of the water, with the meshes of a strip and of what goes on beyond them, once they are on the
    /// renderer.
    fn waves(&self) -> Option<(Waves, [MeshId; 2])> {
        let waves = self.air.waves.filter(|waves| waves.height > 0.0)?;
        let Swell { strips, rest, ready } = &self.swell;
        let meshes = [*strips.get(&waves.width())?, (*rest)?];
        meshes.iter().all(|mesh| ready.contains(mesh)).then_some((waves, meshes))
    }

    /// Takes on the air of a place, and makes what its waves need.
    fn blow(&mut self, air: Air) {
        self.air = air;
        let size = self.place.as_ref().and_then(|place| Some(place.heights.as_ref()?.size()));
        let (Some(waves), Some(size)) = (air.waves, size) else { return };
        let far = reach(size);
        let catalog = &mut self.catalog;
        let mut make = |width: f32| {
            let corner =
                |x: f32, y: f32| vertex(Vec3::new(x, y, 0.0), Vec3::Z, [x / WAVES, y / WAVES]);
            let vertices =
                vec![corner(0.0, -far), corner(width, -far), corner(width, far), corner(0.0, far)];
            catalog.made("waves", MeshContent { vertices, indices: vec![0, 1, 2, 0, 2, 3] })
        };
        self.swell.rest.get_or_insert_with(|| make(far));
        let power = waves.width();
        self.swell.strips.entry(power).or_insert_with(|| make((power as f32).exp2()));
    }

    /// Makes all particles of the module ready, for scripts that may ask for any of them.
    pub fn bring_particles(&mut self) -> Result<()> {
        self.flames.learn_all(&mut self.catalog)
    }

    /// A material like that of this name with another picture on it, red, green, blue and alpha from the upper left
    /// corner.
    pub fn painted(&mut self, name: &str, size: [u32; 2], pixels: Vec<u8>) -> Result<MaterialId> {
        self.catalog.painted(name, size, pixels)
    }

    /// Gives an item of whoever came last this material. `item` is its place in [`Person::items`].
    pub(crate) fn wear(&mut self, item: usize, material: MaterialId) {
        self.people.iter_mut().last().into_iter().for_each(|person| person.wear(item, material));
    }

    /// How an item looks when it flies.
    fn missile(&mut self, item: &str) -> Result<Levels> {
        let name = &self.catalog.library.item(item)?.flying;
        let levels = place::levels(&mut self.catalog, name, false)?;
        levels.with_context(|| format!("{item} flies as {name}, which is not there"))
    }
}

/// A part at the frame of its mesh that is nearest to this one. One without frames stays as it is.
fn at_frame<'a>(part: &Part<'a>, wanted: i32) -> Part<'a> {
    let frames = part.mesh.mesh.frames.iter().copied();
    let frame = frames.min_by_key(|frame| frame.abs_diff(wanted)).or(part.frame);
    let (shape, material) = (part.shape.clone(), part.material.clone());
    Part { frame, shape, material, ..*part }
}

/// The first part of something that a pack may have another model for. Faces and hair stay as they are.
fn worn<'p, 'a>(piece: &'p openwarband_assets::Piece<'a>) -> Option<&'p Part<'a>> {
    let part = piece.levels.first()?.1.first()?;
    (part.shape.is_none() && part.material.is_none()).then_some(part)
}

/// Cuts a list into pieces of these lengths. An empty list has an empty piece for each.
fn shares<T>(
    list: &mut [T],
    lengths: impl Iterator<Item = usize>,
) -> impl Iterator<Item = &mut [T]> {
    let mut rest = list;
    lengths.map(move |length| {
        let length = length.min(rest.len());
        rest.split_off_mut(..length).unwrap_or_default()
    })
}

/// What there is to draw of some people, and where each of these draws was in the picture before if there was one.
/// With `on_card`, the graphics card puts some of them together, and what they have on is left out. `first` is where their joints begin among those of all, and `joints` takes them, now and in the picture before.
fn crowd(
    (people, on_card): (&[Dressed], bool),
    mut first: u32,
    (mut joints, mut past): (&mut [Affine], &mut [Affine]),
    (time, before): (f32, Option<f32>),
    eye: Option<Eye>,
) -> (Vec<Draw>, Vec<Affine>) {
    // What the graphics card gets leads from the pose at rest to this one, in the space of the model.
    let fill = |person: &Dressed, bones: &[Affine3A], to: &mut &mut [Affine]| {
        let own = to.split_off_mut(..bones.len()).unwrap_or_default();
        let moves = person.figure.skeleton.joints(bones).map(Affine::from);
        own.iter_mut().zip(moves).for_each(|(to, own)| *to = own);
    };
    let (mut draws, mut transforms) = (vec![], vec![]);
    for person in people.iter().filter(|person| person.is_by_hand(on_card)) {
        let Some((now, earlier)) = person.stands(time, before) else { continue };
        let worn = person.wears(eye, &now.0, false);
        for (_, parts) in worn.filter(|(piece, _)| !(on_card && piece.on_card)) {
            for &(anchor, draw) in parts {
                let transform = Dressed::at(anchor, &now).into();
                let joints = match draw.joints.count {
                    0 => draw.joints,
                    count => JointRange { first, count },
                };
                draws.push(Draw { transform, joints, ..draw });
                let earlier = earlier.as_ref().map(|was| Affine::from(Dressed::at(anchor, was)));
                transforms.extend(earlier);
            }
        }
        first += now.1.len() as u32;
        fill(person, &now.1, &mut joints);
        if let Some((_, bones)) = &earlier {
            fill(person, bones, &mut past);
        }
    }
    (draws, transforms)
}

/// The level of detail that something at a place is drawn with. With `forced` it is always the same one, counted from 1.
/// Without an eye everything is drawn in full.
fn level<'l, T>(
    levels: &'l [(usize, Vec<T>)],
    eye: Option<Eye>,
    forced: u8,
    place: &Affine3A,
) -> Option<&'l [T]> {
    let wanted = match usize::from(forced).checked_sub(1) {
        Some(wanted) => wanted,
        None => eye.map_or(0, |eye| eye.level(place.translation.into())),
    };
    pick(levels, wanted).map(Vec::as_slice)
}

/// A scene on a renderer, ready to draw at any time.
pub struct Stage<'a> {
    pub scene: Scene,
    content: Content<'a>,
    loaded: Loaded,
    sky_map: Option<SkyMap>,
    /// Those of the scene and of the things in it, and behind them those that scripts have added.
    lights: Vec<Light>,
    /// How many of them are the sun and the sky, and how many no script has added.
    of_sky: usize,
    own: usize,
    fires: Vec<Fire>,
    /// What its pictures have beyond its own light. Nothing, unless somebody puts something here.
    pub visuals: Visuals,
    shadows: Shadows,
    /// What the sun sees of the scene, and whether everything was there that belongs to it.
    sun_map: Option<(SunMapId, bool)>,
    keeper: Keeper,
    cast: Cast,
    /// Where everybody is at this moment, by his place among the people.
    units: Vec<Option<Unit>>,
    /// How much is seen from afar, by [`DETAIL`].
    detail: f32,
    /// The picture shows somebody who talks.
    pub talks: bool,
    /// Those who have come since then, and things, until all of their parts are on the renderer.
    waiting: Vec<Waiting<'a>>,
    /// How many of the people have each of the meshes that were bent for somebody. Nobody has those in `idle`; the
    /// one that has been there for longest comes first.
    users: HashMap<MeshId, u32>,
    idle: VecDeque<MeshId>,
    /// Those who have gone, until the renderer knows it.
    gone: Vec<MemberId>,
}

/// Something that is seen as soon as everything that it is made of is there.
enum Waiting<'a> {
    Person(Box<Dressed<'a>>),
    /// What flies, by its number.
    Missile(usize, Levels),
    Thing(Model, Levels, bool),
}

/// Meshes that were bent for somebody and are kept although he has gone, in case somebody like him comes.
const MOST_IDLE: usize = 256;

impl Waiting<'_> {
    fn is_there(&self, loaded: &Loaded) -> bool {
        let has = |(mesh, material): (MeshId, MaterialId)| loaded.has(mesh, material);
        match self {
            Self::Person(person) => person.parts().all(has),
            Self::Missile(_, levels) | Self::Thing(_, levels, _) => {
                levels.iter().flat_map(|(_, parts)| parts).copied().all(has)
            }
        }
    }
}

impl<'a> Stage<'a> {
    pub fn new(renderer: &mut Renderer, library: &'a Library, scene: &Scene) -> Result<Self> {
        Self::spread(renderer, library, scene, Pace { per_frame: Duration::MAX }, |_, _| Ok(()))
    }

    /// Loads with some of the uploads at a time, and runs `frame` after each of them with the share that is there.
    pub fn spread(
        renderer: &mut Renderer,
        library: &'a Library,
        scene: &Scene,
        pace: Pace,
        frame: impl FnMut(&mut Renderer, f32) -> Result<()>,
    ) -> Result<Self> {
        Self::load(renderer, Content::new(library, scene)?, scene, pace, frame)
    }

    /// Loads what a scene holds. Whoever makes the content himself can put more into it before.
    pub fn load(
        renderer: &mut Renderer,
        mut content: Content<'a>,
        scene: &Scene,
        pace: Pace,
        frame: impl FnMut(&mut Renderer, f32) -> Result<()>,
    ) -> Result<Self> {
        let library = content.catalog.library;
        let touched = content.statics.iter().filter(|object| object.solid);
        let finest = touched.filter_map(|object| object.levels.first());
        let wanted = finest.flat_map(|(_, parts)| parts.iter().map(|part| part.0)).collect();
        let loaded = resources::load(renderer, &mut content.catalog, &wanted, pace, frame)?;
        content.swell.look(&loaded);
        let sky_map = match &scene.sky_map {
            None => None,
            Some(map) => {
                let pixels = sky::panorama(library, &map.mesh, map.high_range)?;
                let source = TextureSource::Pixels {
                    size: sky::SIZE,
                    format: PixelFormat::Rgba16Float,
                    levels: &[&pixels],
                };
                Some(SkyMap {
                    texture: renderer.create_texture(source, TextureUse::Color)?,
                    strength: map.strength,
                    light: map.light.unwrap_or(map.strength),
                    turn: map.turn.to_radians(),
                    visible: map.visible,
                })
            }
        };
        let mut lights = scene.lights();
        let of_sky = lights.len();
        content.choose_lamps(of_sky as u32);
        lights.extend(&content.lights);
        let own = lights.len();
        let fires = content.flames.fires();
        let visuals = Visuals::default();
        let parameters = Parameters::of(&visuals::PARAMETERS);
        let scene = scene.clone();
        Ok(Self {
            scene,
            content,
            loaded,
            sky_map,
            lights,
            of_sky,
            own,
            fires,
            visuals,
            shadows: Shadows::of(&parameters),
            sun_map: None,
            keeper: Keeper::default(),
            cast: Cast::default(),
            units: vec![],
            detail: parameters.value(DETAIL) as f32,
            talks: false,
            waiting: vec![],
            users: HashMap::new(),
            idle: VecDeque::new(),
            gone: vec![],
        })
    }

    pub(crate) fn content_mut(&mut self) -> &mut Content<'a> {
        &mut self.content
    }

    pub fn content(&self) -> &Content<'a> {
        &self.content
    }

    /// Dresses somebody whom others move, see [`Self::stand`], and who has this number from them. `places` are the
    /// numbers that they have for his items. They have to know as many bones as he has. He is seen once [`Self::supply`] has got everything that he has on; until then, one
    /// with the same number who was there before is seen in his place.
    pub fn bring(
        &mut self,
        number: usize,
        person: &Person,
        places: Vec<usize>,
        bones: usize,
    ) -> Result<()> {
        let mut dressed = self.content.dress(person, &places)?;
        let Skeleton { name, bones: own, .. } = dressed.figure.skeleton;
        ensure!(
            own.len() == bones,
            "the skeleton {name} of the skin {} has {} bones, and movements are for {bones}",
            dressed.figure.outfit.skin.name,
            own.len()
        );
        dressed.given = Some(Given::default());
        (dressed.number, dressed.places) = (number, places);
        self.take(&dressed);
        self.stop_waiting(number);
        self.waiting.push(Waiting::Person(Box::new(dressed)));
        Ok(())
    }

    /// Gives an item of whoever came last this material. `item` is its place in the list of those that he has.
    pub fn wear(&mut self, item: usize, material: MaterialId) {
        if let Some(Waiting::Person(person)) = self.waiting.last_mut() {
            person.wear(item, material);
        }
    }

    /// Lets whoever has this number go. His place is free for somebody else.
    pub fn dismiss(&mut self, number: usize) {
        self.stop_waiting(number);
        let is_he = |person: &Dressed| person.given.is_some() && person.number == number;
        if let Some(at) = self.content.people.iter().position(is_he) {
            let person = self.content.people.swap_remove(at);
            self.give_back(&person);
        }
    }

    fn stop_waiting(&mut self, number: usize) {
        let is_he = |own: &Waiting| matches!(own, Waiting::Person(own) if own.number == number);
        if let Some(at) = self.waiting.iter().position(is_he)
            && let Waiting::Person(person) = self.waiting.remove(at)
        {
            self.give_back(&person);
        }
    }

    /// Counts the meshes that were only made for somebody.
    fn take(&mut self, person: &Dressed) {
        for (mesh, _) in person.parts().filter(|(mesh, _)| self.content.catalog.is_bent(*mesh)) {
            *self.users.entry(mesh).or_default() += 1;
        }
    }

    fn give_back(&mut self, person: &Dressed) {
        self.gone.extend(person.member);
        for (mesh, _) in person.parts() {
            if let Entry::Occupied(mut count) = self.users.entry(mesh) {
                *count.get_mut() -= 1;
                if *count.get() == 0 {
                    count.remove();
                    self.idle.push_back(mesh);
                }
            }
        }
    }

    /// Makes ready how an item looks when it flies. The answer is its number for [`Self::fly`].
    pub fn bring_missile(&mut self, item: &str) -> Result<usize> {
        let levels = self.content.missile(item)?;
        self.content.missiles.push(vec![]);
        let number = self.content.missiles.len() - 1;
        self.waiting.push(Waiting::Missile(number, levels));
        Ok(number)
    }

    /// Makes ready how a thing looks that scripts may put up. Nothing happens if it is ready.
    pub fn bring_thing(&mut self, model: &Model) -> Result<()> {
        let model = self.content.settled(model.clone());
        // The usual look stays, and this is asked again with the next picture.
        if self.content.is_fetching_thing(&model) {
            return Ok(());
        }
        if self.content.things.takes(&model) {
            let levels = self.content.look_of(&model)?;
            let casts = things::casts_shadow(self.content.catalog.library, &model);
            self.waiting.push(Waiting::Thing(model, levels, casts));
        }
        Ok(())
    }

    /// A material like that of this name with another picture on it, red, green, blue and alpha from the upper left
    /// corner.
    pub fn painted(&mut self, name: &str, size: [u32; 2], pixels: Vec<u8>) -> Result<MaterialId> {
        self.content.catalog.painted(name, size, pixels)
    }

    /// See [`Content::read_ahead`].
    pub fn read_ahead<'i>(&mut self, items: impl IntoIterator<Item = &'i str>) {
        self.content.read_ahead(items);
    }

    /// See [`Content::read_ahead_things`].
    pub fn read_ahead_things<'m>(&mut self, models: impl IntoIterator<Item = &'m Model>) {
        self.content.read_ahead_things(models);
    }

    /// Fits what packs have to somebody who is about to be brought, for as long as there is time. True once he has
    /// everything.
    pub fn fit(&mut self, person: &Person, until: Instant) -> Result<bool> {
        self.content.fit(person, until)
    }

    /// See [`Content::is_fetching_missile`].
    pub fn is_fetching_missile(&mut self, item: &str) -> bool {
        self.content.is_fetching_missile(item)
    }

    /// Whether [`Self::supply`] has anything to do.
    pub fn is_short(&self) -> bool {
        !(self.gone.is_empty() && self.waiting.is_empty() && self.idle.len() <= MOST_IDLE)
            || self.loaded.is_behind(&self.content.catalog)
    }

    /// Gets what those who wait are made of, and lets those be seen who have everything. `until` is when the
    /// calling thread has to be back. Without it, all of them are waited for. True once nobody waits.
    pub fn supply(&mut self, renderer: &mut Renderer, until: Option<Instant>) -> Result<bool> {
        // Before their meshes go.
        self.gone.drain(..).for_each(|member| renderer.remove_member(member));
        let catalog = &mut self.content.catalog;
        self.loaded.catch_up(renderer, catalog, until)?;
        while self.idle.len() > MOST_IDLE {
            let Some(mesh) = self.idle.pop_front() else { break };
            // Somebody may have it again, or it is on the list once more.
            if !self.users.contains_key(&mesh) && !self.idle.contains(&mesh) {
                self.loaded.forget(renderer, &mut self.content.catalog, mesh)?;
            }
        }
        self.content.swell.look(&self.loaded);
        for own in std::mem::take(&mut self.waiting) {
            if !own.is_there(&self.loaded) {
                self.waiting.push(own);
                continue;
            }
            match own {
                Waiting::Person(mut person) => {
                    crate::crowd::join(renderer, &mut person, &self.loaded);
                    let is_he =
                        |own: &&mut Dressed| own.given.is_some() && own.number == person.number;
                    if let Some(place) = self.content.people.iter_mut().find(is_he) {
                        let mut before = std::mem::replace(place, *person);
                        // He goes on from where he was.
                        place.given = before.given.take();
                        self.give_back(&before);
                    } else {
                        self.content.people.push(*person);
                    }
                }
                Waiting::Missile(number, levels) => self.content.missiles[number] = levels,
                Waiting::Thing(model, levels, casts) => {
                    self.content.things.learn(model, levels, casts);
                }
            }
        }
        Ok(self.waiting.is_empty())
    }

    /// Whether somebody with this number can be seen, with all that he has.
    pub fn is_dressed(&self, number: usize) -> bool {
        self.content.people.iter().any(|own| own.given.is_some() && own.number == number)
    }

    /// Moves the people whom somebody else has brought, by their numbers and those of their items. Whoever has no
    /// stand is not seen.
    pub fn stand(&mut self, stand: impl Fn(usize, &[usize], &mut Stand) -> bool + Sync) {
        self.content.people.par_iter_mut().with_min_len(SQUAD / 4).for_each(|person| {
            let Dressed { given, number, places, figure, .. } = person;
            if let Some(given) = given {
                given.take(|own| stand(*number, places, own), figure.skeleton.bones.len());
            }
            person.note_hidden();
        });
    }

    /// Shows these missiles, by the numbers of [`Self::bring_missile`]. They point along their Y. Each has its place, and
    /// where it was in the picture before if that matters.
    pub fn fly(&mut self, missiles: impl IntoIterator<Item = (usize, Affine3A, Option<Affine3A>)>) {
        self.content.flying.clear();
        self.content.flying.extend(missiles);
    }

    /// Changes the light and the air of a place, but not its sky, which is loaded with the scene. False if they are
    /// as they were.
    pub fn change_weather(&mut self, place: &Place) -> Result<bool> {
        if self.scene.place.as_ref() == Some(place) {
            return Ok(false);
        }
        self.scene.place = Some(place.clone());
        self.content.blow(place.air);
        day::light(&mut self.scene, self.content.catalog.library)?;
        let sky = self.scene.lights();
        self.own = self.own - self.of_sky + sky.len();
        self.lights.splice(..self.of_sky, sky);
        self.of_sky = self.scene.lights.len();
        Ok(true)
    }

    /// Shows the particles and lamps that scripts have added until now, in place of those from before.
    pub fn decorate(&mut self, added: &[Added], lamps: &[Light]) {
        self.content.flames.follow(added);
        let is_new = self.lights.len() > self.own || !(lamps.is_empty() && added.is_empty());
        self.lights.truncate(self.own);
        self.lights.extend(lamps);
        if is_new {
            self.fires = self.content.flames.fires();
            self.visuals.light(&self.lights, self.own, &self.fires);
        }
    }

    /// Lets the particles of a system come all at once: a share of those that it gives off in one second.
    pub fn burst(&mut self, system: u32, place: &Affine3A, strength: f32) {
        self.content.flames.burst(system, place, strength);
    }

    /// Where an item is that somebody has, by the numbers from [`Self::bring`]. Nothing for one that is not to be
    /// seen.
    pub fn item(&self, number: usize, place: usize) -> Option<Affine3A> {
        let is_he = |own: &&Dressed| own.given.is_some() && own.number == number;
        let person = self.content.people.iter().find(is_he)?;
        let item = person.places.iter().position(|own| *own == place)?;
        let piece = person.pieces.iter().find(|piece| piece.item == Some(item))?;
        let (anchor, _) = piece.levels.first()?.1.first()?;
        let (now, _) = person.stands(0.0, None).filter(|_| !person.hides(piece, false))?;
        let (_, turn, place) = Dressed::at(*anchor, &now).to_scale_rotation_translation();
        Some(Affine3A::from_rotation_translation(turn, place))
    }

    /// What the surfaces look like that can be touched.
    pub fn looks(&self) -> Looks {
        let Loaded { contents, spheres, kept, .. } = &self.loaded;
        let Content { statics, catalog, .. } = &self.content;
        let soils = self.content.place.as_ref().map(|place| place.soils.clone());
        let (mut materials, textures) = (catalog.materials.clone(), kept.clone());
        for (_, material) in &mut materials {
            if let Some(technique) = material.technique {
                let rule = catalog.rules[technique.id.0 as usize];
                let share = techniques::straight(rule);
                if techniques::takes_light(rule) {
                    material.color[..3].iter_mut().for_each(|color| *color *= share);
                    material.technique = None;
                    continue;
                }
                // It counts on the numbers of the texture.
                let darken = |color: &mut f32| *color *= share.powf(1.0 / 2.2);
                material.color[..3].iter_mut().for_each(darken);
                let covers = material.cover.iter_mut().flat_map(|cover| &mut cover.surfaces);
                covers.flatten().flat_map(|surface| &mut surface.color).for_each(darken);
            }
        }
        Looks::new(statics, contents, spheres, materials, textures, soils.unwrap_or_default())
    }

    pub fn load_report(&self) -> &LoadReport {
        &self.loaded.report
    }

    /// Frees everything that the scene has on the renderer.
    pub fn destroy(self, renderer: &mut Renderer) -> Result<()> {
        let Self { mut visuals, content, loaded, sky_map, sun_map, gone, .. } = self;
        if let Some((map, _)) = sun_map {
            renderer.destroy_sun_map(map)?;
        }
        let members = content.people.iter().filter_map(|person| person.member);
        members.chain(gone).for_each(|member| renderer.remove_member(member));
        visuals.remove(renderer)?;
        loaded.destroy(renderer)?;
        if let Some(map) = sky_map {
            renderer.destroy_texture(map.texture)?;
        }
        Ok(())
    }

    /// What decides on the levels of detail. Scenes without a place are windows that show somebody or something.
    fn eye(&self, camera: &Camera) -> Eye {
        let of_place = self.scene.place.as_ref().map(|_| self.detail);
        let Scene { size, .. } = self.scene;
        match self.scene.detail.or(of_place) {
            Some(detail) => Eye::new(camera, &Sight { size, detail, talks: self.talks }),
            None => Eye::in_full(camera),
        }
    }

    /// A place of the game has the shadows of the original, unless somebody wants others.
    fn has_usual_shadows(&self) -> bool {
        let Scene { effects, place, .. } = &self.scene;
        effects.shadows.is_some() && place.is_some() && !self.shadows.everybody
    }

    /// Towards the sun, if it throws the shadows of the original.
    fn sun(&self) -> Option<Vec3> {
        let sun = self.lights.iter().find(|light| light.casts_shadow);
        let sun = sun.filter(|sun| sun.kind == LightKind::Directional && self.has_usual_shadows());
        sun.and_then(|sun| Vec3::from(sun.place).try_normalize())
    }

    /// Whether [`Self::shade_scene`] has anything to do.
    pub fn lacks_shadows(&self) -> bool {
        let wanted = self.shadows.scene && self.sun().is_some();
        self.sun_map.map_or(wanted, |(_, is_whole)| !(wanted && is_whole))
    }

    /// Draws what the sun sees of the scene, once. What is there then is all that ever throws a shadow there.
    pub fn shade_scene(&mut self, renderer: &mut Renderer) -> Result<()> {
        if !self.lacks_shadows() {
            return Ok(());
        }
        if let Some((map, _)) = self.sun_map.take() {
            renderer.destroy_sun_map(map)?;
        }
        let sun = self.sun().filter(|_| self.shadows.scene);
        let (Some(towards), content) = (sun, &self.content) else { return Ok(()) };
        let things = &content.things;
        let still = content.statics.iter().filter(|own| {
            own.casts && !own.thing.is_some_and(|thing| things.hidden.contains(&thing))
        });
        let still = still.map(|own| (&own.levels, own.place));
        let shown = things.shown.iter().filter(|(model, ..)| things.casts[*model]);
        let shown = shown.map(|(model, place, ..)| (&things.levels[*model], *place));
        let (mut draws, mut low, mut high) = (vec![], Vec3::INFINITY, Vec3::NEG_INFINITY);
        for (levels, place) in still.chain(shown) {
            for &(mesh, material) in levels.first().into_iter().flat_map(|(_, parts)| parts) {
                let sphere = self.loaded.spheres[mesh.0 as usize];
                let Affine3A { matrix3: axes, .. } = place;
                let stretch = [axes.x_axis, axes.y_axis, axes.z_axis].map(|axis| axis.length());
                let radius = sphere.radius * stretch.into_iter().fold(0.0, f32::max);
                let middle = place.transform_point3(sphere.center);
                (low, high) = (low.min(middle - radius), high.max(middle + radius));
                draws.push(Draw {
                    transform: place.into(),
                    ..self.loaded.ready(plain(mesh, material))
                });
            }
        }
        // Nobody goes beyond the ground, and the hills around it are far away.
        if let Some(heights) = content.place.as_ref().and_then(|place| place.heights.as_ref()) {
            let (size, lowest) = (heights.size(), heights.lowest());
            (low, high) = (Vec3::new(0.0, 0.0, lowest), size.extend(heights.highest() + TALL));
        }
        if draws.is_empty() {
            return Ok(());
        }
        let is_whole = !self.waiting.iter().any(|own| matches!(own, Waiting::Thing(..)));
        let desc = SunMapDesc {
            towards: towards.into(),
            low: low.into(),
            high: high.into(),
            resolution: (self.shadows.size * FINER).min(MOST_TEXELS),
            softness: SOFT,
        };
        self.sun_map = Some((renderer.create_sun_map(&desc, &draws)?, is_whole));
        Ok(())
    }

    /// Chooses who has a shadow of his own at a moment, before anything of it is drawn.
    pub fn shade_people(&mut self, camera: &Camera, time: f32, others: &[Other]) {
        const NOBODY: u32 = u32::MAX;
        /// Whose names these are. Those of others have lower numbers.
        const OF_SCENE: u64 = 1 << 62;
        const OF_MISSION: u64 = 1 << 63;
        self.cast.list.clear();
        let Some(sun) = self.sun().filter(|_| self.shadows.people) else { return };
        let (people, eye) = (&self.content.people, self.eye(camera));
        let unit = |own: &Dressed| {
            let place = |own: &Affine3A| Vec3::from(own.translation);
            let Some(Given { now, before, .. }) = &own.given else {
                let place = place(&own.figure.transform);
                let (number, horse, is_player) = (NOBODY, NOBODY, false);
                return Some(Unit { number, horse, is_player, place, before: place });
            };
            let now = now.as_ref()?;
            Some(Unit {
                number: own.number as u32,
                horse: now.horse.map_or(NOBODY, |horse| horse as u32),
                is_player: now.is_player,
                place: place(&now.place),
                before: place(&before.as_ref().unwrap_or(now).place),
            })
        };
        people.par_iter().with_min_len(SQUAD).map(unit).collect_into_vec(&mut self.units);
        let units = || (0..).zip(&self.units).filter_map(|(who, own)| Some((who, own.as_ref()?)));
        // Who rides each horse, by the numbers of those who are there.
        let numbers = units().map(|(_, own)| own.number).filter(|number| *number != NOBODY);
        let mut riders = vec![None; numbers.max().map_or(0, |most| most as usize + 1)];
        for (_, own) in units().filter(|(_, own)| own.number != NOBODY) {
            riders[own.number as usize] = Some(NOBODY);
        }
        for (who, own) in units() {
            if let Some(Some(rider)) = riders.get_mut(own.horse as usize) {
                *rider = who;
            }
        }
        let crowd = shades::crowd(eye.position, units().map(|(_, own)| own.place));
        let casters = units().filter_map(|(who, own)| {
            let rides = riders.get(own.horse as usize).is_some_and(Option::is_some);
            let name = match own.number {
                NOBODY => OF_SCENE | u64::from(who),
                number => OF_MISSION | u64::from(number),
            };
            let Unit { place, before, is_player, .. } = *own;
            (!rides).then_some(Caster { name, place, before, is_player, who: who as usize })
        });
        let more = (people.len()..).zip(others).map(|(who, own)| Caster {
            name: own.name,
            place: own.place,
            before: own.before,
            is_player: false,
            who,
        });
        let (rule, view) = (self.shadows.rule, (camera, self.scene.size));
        let chosen = self.keeper.choose(view, &rule, (sun, crowd), casters.chain(more));

        let Cast { list, moved, draws, joints, sheet, .. } = &mut self.cast;
        draws.clear();
        joints.clear();
        *sheet = self.content.sheet.map(|sheet| self.loaded.textures[sheet.0 as usize]);
        let mut ranges = vec![];
        for own in &chosen {
            let (first, who) = (draws.len() as u32, own.caster.who);
            let Some(person) = people.get(who) else {
                let other = &others[who - people.len()];
                let begun = joints.len() as u32;
                draws.extend(other.draws.iter().map(|draw| {
                    let JointRange { first, count } = draw.joints;
                    let first = if count > 0 { first - other.first + begun } else { 0 };
                    Draw { joints: JointRange { first, count }, ..*draw }
                }));
                joints.extend(other.joints);
                let end = draws.len() as u32;
                ranges.push([first, end, end]);
                continue;
            };
            let rider = self.units[who].and_then(|own| *riders.get(own.number as usize)?);
            let rider = rider.and_then(|rider| people.get(rider as usize));
            let mut extras = vec![];
            for person in std::iter::once(person).chain(rider) {
                let Some((posed, _)) = person.stands(time, None) else { continue };
                let begun = joints.len() as u32;
                for (piece, parts) in person.wears(Some(eye), &posed.0, true) {
                    let to = if piece.is_extra { &mut extras } else { &mut *draws };
                    to.extend(parts.iter().map(|&(anchor, draw)| {
                        let count = draw.joints.count;
                        let first = if count > 0 { begun } else { 0 };
                        let transform = Dressed::at(anchor, &posed).into();
                        let joints = JointRange { first, count };
                        self.loaded.ready(Draw { transform, joints, ..draw })
                    }));
                }
                joints.extend(person.figure.skeleton.joints(&posed.1).map(Affine::from));
            }
            let extra = draws.len() as u32;
            draws.append(&mut extras);
            ranges.push([first, extra, draws.len() as u32]);
        }
        *list = self.keeper.shades(&chosen, &rule, time, &ranges);
        moved.clear();
        moved.extend(chosen.iter().map(|own| own.caster.place - own.caster.before));
    }

    /// What there is to draw, for a camera. `before` is the time of the frame before this one, if
    /// there was one.
    pub fn moment(&self, camera: &Camera, time: f32, before: Option<f32>) -> Moment {
        self.moment_in(Moment::default(), camera, time, before)
    }

    /// The same in the lists of another moment that nobody needs any more.
    pub fn moment_in(
        &self,
        old: Moment,
        camera: &Camera,
        time: f32,
        before: Option<f32>,
    ) -> Moment {
        let view = Some((self.eye(camera), &self.loaded.spheres[..]));
        // Lamps only know the shadows of what the processor has put where it is.
        let on_card = !self.visuals.has_lamp_shadows();
        let mut moment = self.content.moment_in(old, (time, before), view, on_card);
        moment.cast = Cast { people: moment.cast.people, ..self.cast.clone() };
        let (meshes, materials) = (&self.loaded.meshes, &self.loaded.materials);
        moment.draws.par_iter_mut().with_min_len(4096).for_each(|draw| {
            draw.mesh = meshes[draw.mesh.0 as usize];
            draw.material = materials[draw.material.0 as usize];
        });
        moment
    }

    /// Flames, sparks and smoke of the scene at a time, which go over a frame.
    pub fn flames(&mut self, camera: &Camera, time: f32) -> Vec<Sprites> {
        let mut sprites = self.content.flames.draw(camera, time);
        for Sprites { picture, .. } in &mut sprites {
            *picture = picture.map(|id| self.loaded.textures[id.0 as usize]);
        }
        sprites
    }

    /// Whether anything that is done to a picture needs to know where everything was in the one before.
    pub fn asks_before(&self) -> bool {
        self.scene.effects().temporal_antialiasing || self.visuals.any()
    }

    /// The frame that shows a moment in the light of the scene. The moment may have got more to draw
    /// since the scene gave it.
    pub fn frame<'f>(
        &'f self,
        camera: Camera,
        moment: &'f Moment,
        index: u32,
        time: f32,
        before: Option<f32>,
    ) -> Frame<'f> {
        let scene = &self.scene;
        let previous =
            Previous { transforms: &moment.transforms_before, joints: &moment.joints_before };
        let (effects, is_usual) = (scene.effects(), self.has_usual_shadows());
        let frame = Frame {
            lights: &self.lights,
            sky: scene.sky,
            ground: scene.ground,
            sky_map: self.sky_map,
            fog: scene.fog(),
            swell: self.content.swell_at(time),
            background: scene.background,
            time,
            index,
            effects: render::Effects { shadows: effects.shadows.filter(|_| !is_usual), ..effects },
            sun_map: self.sun_map.map(|(map, _)| map).filter(|_| is_usual),
            shades: moment.shades().filter(|_| is_usual),
            output: scene.output(),
            encoded: scene.encoded,
            mirror: self.content.place.as_ref().and_then(|place| place.water),
            gloss: scene.gloss,
            joints: &moment.joints,
            draws: &moment.draws,
            crowd: moment.crowd(),
            only_light: &moment.only_light,
            order: scene.order(),
            previous: before.map(|_| previous),
            occlusion_culling: scene.occlusion_culling,
            ..Frame::new(camera)
        };
        self.visuals.over(frame, moment, self.indoors())
    }

    /// Those of the scene and of the things in it.
    pub fn lights(&self) -> &[Light] {
        &self.lights
    }

    /// Everything in the scene that burns.
    pub fn fires(&self) -> &[Fire] {
        &self.fires
    }

    /// Looks up what the parameters of the picture are at present, for the hour and the weather of the scene.
    pub fn follow(&mut self, parameters: &Parameters) {
        let place = self.scene.place.clone().unwrap_or_default();
        let weights = visuals::weights_of(&place, self.indoors());
        self.detail = parameters.value(DETAIL) as f32;
        self.shadows = Shadows::of(parameters);
        self.visuals.follow(parameters, &weights);
        self.visuals.light(&self.lights, self.own, &self.fires);
    }

    /// The scene is a room.
    pub fn indoors(&self) -> bool {
        self.content.place.as_ref().is_some_and(|place| place.report.indoors)
    }

    /// Draws one frame as the scene's own camera sees it.
    pub fn render(
        &mut self,
        renderer: &mut Renderer,
        target: TargetId,
        index: u32,
        time: f32,
        before: Option<f32>,
    ) -> Result<Report> {
        let camera = self.scene.camera();
        self.shade_scene(renderer)?;
        self.shade_people(&camera, time, &[]);
        let flames = self.flames(&camera, time);
        let strokes: Vec<_> = flames.iter().map(Sprites::stroke).collect();
        let moment = self.moment(&camera, time, before);
        let frame = self.frame(camera, &moment, index, time, before);
        Ok(renderer.render_over(target, &frame, Over { strokes: &strokes, ..Over::default() })?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Somebody with so many bones, or nobody.
    fn stand(bones: Option<usize>) -> impl FnOnce(&mut Stand) -> bool {
        move |own| {
            own.poses =
                [(); 2].map(|()| Arc::new(vec![Affine3A::IDENTITY; bones.unwrap_or_default()]));
            bones.is_some()
        }
    }

    #[test]
    fn a_script_says_at_which_level_something_is_always_drawn() {
        let levels: Vec<(usize, Vec<u8>)> = [0, 1, 3].map(|n| (n, vec![n as u8])).to_vec();
        let drawn =
            |forced: u8| level(&levels, None, forced, &Affine3A::IDENTITY).map(|parts| parts[0]);
        // Without one and without an eye it is the finest. A level that is missing is the next finer one.
        assert_eq!([0, 1, 2, 3, 4, 5].map(drawn), [0, 0, 1, 1, 3, 3].map(Some));
    }

    #[test]
    fn what_hangs_on_somebody_has_the_number_of_its_place() {
        let numbers = [(PieceKind::Held, 0), (PieceKind::Held, 3), (PieceKind::Carried, 1)];
        assert_eq!(
            numbers.map(|(kind, place)| number_of(kind, Some(place))),
            [9, 12, 18].map(Some)
        );
        assert_eq!(number_of(PieceKind::Hand(Side::Right), None), Some(23));
        // There are numbers for four weapons, and not for clothes that somebody holds.
        assert_eq!(
            [number_of(PieceKind::Held, Some(5)), number_of(PieceKind::Held, None)],
            [None; 2]
        );
    }

    #[test]
    fn a_pose_keeps_its_name_for_as_long_as_it_stays() {
        let poses = [(); 4].map(|()| Arc::new(vec![Affine3A::IDENTITY]));
        let mut given = Given::default();
        let mut take = |from: usize, to: usize, is_seen: bool| {
            let between = |own: &mut Stand| {
                own.poses = [from, to].map(|pose| poses[pose].clone());
                is_seen
            };
            given.take(between, 1);
            given.names
        };
        assert_eq!(take(0, 0, true), [1, 1]);
        assert_eq!(take(0, 1, true), [1, 2]);
        assert_eq!(take(0, 1, true), [1, 2]);
        assert_eq!(take(1, 2, true), [2, 3]);
        assert_eq!(take(3, 2, true), [4, 3]);
        // While he is away nobody holds his poses, and another one may take their place in the memory.
        take(3, 2, false);
        assert_eq!(take(3, 2, true), [5, 6]);
    }

    #[test]
    fn a_stand_for_another_skeleton_is_not_taken() {
        let mut given = Given::default();
        given.take(stand(Some(20)), 20);
        assert!(given.now.is_some() && given.before.is_none());
        for wrong in [Some(19), Some(21), Some(0), None] {
            given.take(stand(Some(20)), 20);
            given.take(stand(wrong), 20);
            assert!(given.now.is_none() && given.before.is_some());
        }
    }

    /// A rider on his horse, somebody beside them, and somebody far away, on a plain of Native.
    #[test]
    #[ignore = "needs OPENWARBAND_GAME and a graphics card"]
    fn people_near_the_camera_have_shadows_and_a_rider_shares_that_of_his_horse() {
        use crate::{army, scene::Army};
        use openwarband_render::{DeviceOptions, TargetDesc, TargetFormat};
        use openwarband_table::By;

        let game = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME");
        let library = Library::open(game.as_ref(), "Native").unwrap();
        let options = DeviceOptions { validation: true, ..Default::default() };
        let mut renderer = Renderer::new(&options).unwrap();
        assert!(renderer.adapter().validation, "validation is not on, see CONTRIBUTING.md");
        let place = Place { scene: "scn_random_multi_plain_large".into(), ..Default::default() };
        let mut scene = day::visit(&library, place, [640, 360]).unwrap();
        scene.camera.look([168.0, 490.0, 5.0], [0.0, 1.0, -0.3]);
        let mut stage = Stage::new(&mut renderer, &library, &scene).unwrap();
        let desc = TargetDesc { size: scene.size, format: TargetFormat::Rgba8, shared: false };
        let target = renderer.create_target(&desc).unwrap();

        let army = Army { soldiers: 3, position: Some([168.0, 496.0]), ..Default::default() };
        let soldiers = army::muster(&library, stage.content().place.as_ref(), &army).unwrap();
        let horse = Person {
            horse: true,
            items: vec!["itm_warhorse".into()],
            action: String::new(),
            ..soldiers[0].clone()
        };
        let people = [&[horse], &soldiers[..]].concat();
        let mut clips = Clips::new();
        let figures: Vec<_> =
            people.iter().map(|own| Figure::new(&library, &mut clips, own).unwrap()).collect();
        for (number, (person, figure)) in people.iter().zip(&figures).enumerate() {
            let places = (0..person.items.len()).collect();
            stage.bring(number, person, places, figure.skeleton.bones.len()).unwrap();
        }
        assert!(stage.supply(&mut renderer, None).unwrap());
        let poses: Vec<_> = figures.iter().map(|own| Arc::new(own.pose(0.0))).collect();
        stage.stand(|number, places, own| {
            let far = if number == 3 { glam::Vec3::Y * 200.0 } else { glam::Vec3::ZERO };
            *own = Stand {
                place: Affine3A::from_translation(far) * figures[number].transform,
                poses: [(); 2].map(|()| poses[number].clone()),
                left: vec![i32::MAX; places.len()],
                horse: (number == 1).then_some(0),
                ..Stand::default()
            };
            true
        });

        let mut passes = |stage: &mut Stage, index: u32| -> BTreeSet<&str> {
            let report = stage.render(&mut renderer, target, index, 0.0, None).unwrap();
            report.passes.iter().map(|pass| pass.name).collect()
        };
        let first = passes(&mut stage, 0);
        assert!(first.contains("people's shadows") && !first.contains("shadow 0"), "{first:?}");
        assert!(!stage.lacks_shadows(), "the scene is drawn once");
        // Nothing of them is drawn again at the same moment.
        assert!(!passes(&mut stage, 1).contains("people's shadows"));
        let moment = stage.moment(&scene.camera(), 0.0, None);
        let shades = moment.shades().unwrap();
        let worn = |number: usize| {
            let own = stage.content.people.iter().find(|own| own.number == number).unwrap();
            let (now, _) = own.stands(0.0, None).unwrap();
            let eye = Some(stage.eye(&scene.camera()));
            own.wears(eye, &now.0, true).map(|(_, parts)| parts.len() as u32).sum::<u32>()
        };
        let mut counts: Vec<_> =
            shades.list.iter().map(|own| own.draws[2] - own.draws[0]).collect();
        let mut wanted = [worn(0) + worn(1), worn(2)];
        counts.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(counts, wanted);

        // As in newer games, and back.
        let mut parameters = Parameters::of(&visuals::PARAMETERS);
        parameters.set(By::Player, "shadows.everybody", true).unwrap();
        stage.follow(&parameters);
        let all = passes(&mut stage, 2);
        assert!(all.contains("shadow 3") && !all.contains("people's shadows"), "{all:?}");
        for name in ["shadows.everybody", "shadows.people", "shadows.scene"] {
            parameters.set(By::Player, name, false).unwrap();
        }
        stage.follow(&parameters);
        let none = passes(&mut stage, 3);
        assert!(none.iter().all(|name| !name.contains("shadow")), "{none:?}");
        stage.destroy(&mut renderer).unwrap();
        assert_eq!(renderer.messages(), [""; 0]);
    }
}
