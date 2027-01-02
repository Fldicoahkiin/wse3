//! Draws many people whom others move, with as little work for the processor as there can be.
//!
//! The graphics card keeps what everybody wears and holds, and his last poses. For each frame it gets where he is, how
//! far he has come from one pose to the next, and which of his parts are drawn. `crowd_bend.wgsl` blends his bones,
//! `crowd_place.wgsl` puts these parts where they belong, and `crowd_look.wgsl` lists for each view what is seen in it.

use crate::{
    Affine, MaterialId, MeshId, Result,
    bounds::MeshBounds,
    cull::{NUMBERS, Round, Tiles},
    gpu::{Buffer, BufferKind, Device, Dispatch, Pipeline, Resource},
    picture::{Groups, Steps},
    shader::Shader,
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3, Vec4};
use rayon::prelude::*;
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
};

/// Joints that a member can have. Whoever has more is drawn in the usual way.
pub const CROWD_JOINTS: usize = 32;
/// Poses of each member that are kept: the one that he comes from, and the one that he goes to.
const POSES: usize = 2;
/// A bit for each piece of a member says whether it is hidden.
pub const CROWD_PIECES: usize = 64;
/// Parts of all members together. Each group of a compute shader takes 32, and there can be 65,535 groups.
const MOST_PARTS: usize = 65_535 * 32;
/// Groups for poses take 8 members each.
const MOST_MEMBERS: usize = 65_535;
const NONE: u32 = u32::MAX;
/// Levels of detail that a member can have.
const DETAILS: usize = 5;
/// Words of `crowd_look.wgsl` whose sums one group of workers finds.
const BLOCK: u32 = 128;

/// Something that a member wears or holds, at one level of detail.
#[derive(Clone, Debug, PartialEq)]
pub struct CrowdPart {
    pub mesh: MeshId,
    pub material: MaterialId,
    /// The joint that it hangs from, and where it is then as seen from the skeleton at rest. Without one, it stands where
    /// the member does.
    pub hangs: Option<(u32, Affine)>,
    /// Its vertices follow the joints.
    pub bends: bool,
    /// Linear, multiplied with the material and the vertex colour.
    pub color: [f32; 4],
    pub uv_offset: [f32; 2],
    /// A sphere around all vertices of the mesh at rest: its middle, and its radius.
    pub sphere: [f32; 4],
    /// It is drawn if the level of detail of the member is the first of these or above it, and below the second.
    pub levels: [u8; 2],
    /// Its number among the pieces of the member. Parts of the same piece are the levels of one thing.
    pub piece: u8,
}

/// A member for as long as he is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemberId(pub(crate) u32);

/// How a member stands in a frame.
#[derive(Clone, Copy, Debug)]
pub struct Stance {
    pub member: MemberId,
    pub place: Affine,
    /// In the frame before.
    pub place_before: Affine,
    /// Names of the poses between which he is. The same pose has the same name in the next frame, and no other pose of his
    /// ever has it.
    pub poses: [u64; 2],
    /// How far he has come from the one to the other.
    pub share: f32,
    /// A bit for each of his pieces that is not to be seen.
    pub hidden: u64,
    /// The level of detail of everything on him, from 0 for the finest to 4.
    pub level: u8,
}

/// Where a bone is as seen from the member, and how it is turned. Bones do not stretch.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Bone {
    place: [f32; 3],
    /// The four numbers of a quaternion, in 32,767ths.
    turn: [i16; 4],
}

impl Bone {
    pub fn new(turn: Quat, place: Vec3) -> Self {
        let turn = turn.to_array().map(|part| (part * f32::from(i16::MAX)).round() as i16);
        Self { place: place.into(), turn }
    }
}

/// Knows the bones of a crowd. Many cores ask at once.
pub trait CrowdBones: Sync {
    /// The bones in the one or the other of the poses of a stance, which is named by its place in
    /// [`CrowdFrame::stances`]. Only asked for poses that the graphics card does not have.
    fn write(&self, stance: usize, pose: usize, to: &mut [Bone]);
}

impl std::fmt::Debug for dyn CrowdBones + '_ {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("bones")
    }
}

/// The crowd of a frame.
#[derive(Clone, Copy, Debug)]
pub struct CrowdFrame<'a> {
    /// Everybody who is seen, each of them once. The others are not drawn.
    pub stances: &'a [Stance],
    pub bones: &'a dyn CrowdBones,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Settings {
    counts: [u32; 4],
    sizes: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Member {
    place: Affine,
    place_before: Affine,
    first_joint: u32,
    joints: u32,
    poses: [u32; 2],
    share: f32,
    rest: u32,
    is_new: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Part {
    offset: Affine,
    color: [f32; 4],
    sphere: [f32; 4],
    uv_offset: [f32; 2],
    member: u32,
    joint: u32,
    reach: u32,
    reach_count: u32,
    pad: [u32; 2],
}

impl Part {
    const NOBODY: Self = Self {
        offset: Affine::IDENTITY,
        color: [0.0; 4],
        sphere: [0.0; 4],
        uv_offset: [0.0; 2],
        member: NONE,
        joint: NONE,
        reach: 0,
        reach_count: 0,
        pad: [0; 2],
    };
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PartNews {
    part: Part,
    slot: u32,
    pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PoseNews {
    slot: u32,
    first: u32,
    count: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Reach {
    center: [f32; 3],
    radius: f32,
    joint: u32,
    pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BatchNumbers {
    first: u32,
    count: u32,
    indices: u32,
    pad: u32,
}

/// Sizes of tiles, see `cull.rs`.
const LEVELS: usize = 6;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LookSettings {
    view_projection: [[f32; 4]; 4],
    picture: [f32; 4],
    counts: [u32; 4],
    levels: [[u32; 4]; LEVELS],
    planes: [[f32; 4]; 6],
}

/// Parts of one mesh and one material, which one call draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Batch {
    pub mesh: MeshId,
    pub material: MaterialId,
}

/// The order of batches: the state of the pipeline, the material and the mesh.
type BatchKey = (u32, u32, u32);

/// A batch for as long as somebody has a part of it.
struct Kept {
    batch: Batch,
    key: BatchKey,
    indices: u32,
    parts: u32,
}

/// A part of a member at one level of detail: where it is among all parts, and its batch.
#[derive(Clone, Copy, Default)]
struct Worn {
    part: u32,
    batch: u32,
}

/// People whose parts one core lists.
const LISTED: usize = 1024;

/// The parts that some people wear in a frame, sorted by their batches.
#[derive(Default)]
struct Listed {
    /// As they come, person by person.
    chosen: Vec<Worn>,
    parts: Vec<u32>,
    /// Where each batch begins in `parts`, and the end of the last one.
    begins: Vec<u32>,
}

impl Listed {
    /// Sorts what was chosen. Batches come by these ranks, and the parts of each of them stay in their order.
    fn sort(&mut self, ranks: &[u32], batches: usize) {
        let Self { chosen, parts, begins } = self;
        // Each batch is counted two places further on, so that filling it makes its begin out of the one before.
        begins.clear();
        begins.resize(batches + 2, 0);
        for own in &*chosen {
            begins[ranks[own.batch as usize] as usize + 2] += 1;
        }
        for at in 2..begins.len() {
            begins[at] += begins[at - 1];
        }
        parts.clear();
        parts.resize(chosen.len(), 0);
        for own in &*chosen {
            let place = &mut begins[ranks[own.batch as usize] as usize + 1];
            parts[*place as usize] = own.part;
            *place += 1;
        }
    }

    /// Those of the batch with this rank.
    fn of(&self, rank: usize) -> &[u32] {
        &self.parts[self.begins[rank] as usize..self.begins[rank + 1] as usize]
    }
}

/// What a member wears at one level of detail: a piece of the list of all that is worn. Everybody's stands in one list, since
/// it is read for each frame.
#[derive(Clone, Copy, Default)]
struct Look {
    first: u32,
    count: u32,
}

/// Someone who has a place.
struct Known {
    parts: Range<u32>,
    /// What is worn of him in the lists of all.
    worn: Range<u32>,
    /// The batch of each of his parts.
    used: Vec<u32>,
    joints: u32,
    rest: u32,
    /// The names of his poses that the graphics card has.
    poses: [Option<u64>; POSES],
    /// The last frame that he was in.
    seen: Option<u64>,
}

impl Known {
    /// The places of two poses among those that are kept, and whether each of them has to be told first.
    fn find(&mut self, wanted: [u64; POSES]) -> [(usize, bool); POSES] {
        let places = wanted.map(|name| self.poses.iter().position(|own| *own == Some(name)));
        let found = match places {
            [Some(from), Some(to)] => [(from, false), (to, false)],
            [Some(from), None] => [(from, false), (1 - from, true)],
            [None, Some(to)] => [(1 - to, true), (to, false)],
            [None, None] if wanted[0] == wanted[1] => [(0, true), (0, false)],
            [None, None] => [(0, true), (1, true)],
        };
        for (name, (place, _)) in wanted.into_iter().zip(found) {
            self.poses[place] = Some(name);
        }
        found
    }
}

/// A pose that the graphics card does not have.
struct Missing {
    /// Places among the stances, and which of the two poses.
    stance: u32,
    pose: u32,
    /// Where it goes to, for whom and to which of his places.
    to: (u32, usize),
    first: u32,
    count: u32,
}

/// Free places in a list, as ranges that do not touch.
#[derive(Default)]
struct Places {
    free: BTreeMap<u32, u32>,
    end: u32,
}

impl Places {
    fn take(&mut self, count: u32) -> u32 {
        let fits = self.free.iter().find(|(_, length)| **length >= count).map(|(a, b)| (*a, *b));
        let Some((first, length)) = fits else {
            let first = self.end;
            self.end += count;
            return first;
        };
        self.free.remove(&first);
        if length > count {
            self.free.insert(first + count, length - count);
        }
        first
    }

    fn give_back(&mut self, range: Range<u32>) {
        if range.is_empty() {
            return;
        }
        let (mut first, mut length) = (range.start, range.end - range.start);
        if let Some(after) = self.free.remove(&range.end) {
            length += after;
        }
        if let Some((&before, &own)) = self.free.range(..first).next_back()
            && before + own == first
        {
            (first, length) = (before, own + length);
        }
        self.free.insert(first, length);
    }
}

/// A list on the graphics card that grows with what is in it.
struct Growing {
    buffer: Buffer,
    capacity: usize,
    kind: BufferKind,
    stride: usize,
    /// What the graphics card has is not what there is now.
    is_old: bool,
}

impl Growing {
    fn new(device: &mut dyn Device, kind: BufferKind, stride: usize, first: usize) -> Result<Self> {
        let buffer = device.create_buffer(kind, (stride * first) as u64, &[], false)?;
        Ok(Self { buffer, capacity: first, kind, stride, is_old: true })
    }

    /// Makes room for so many. True if what was there is gone.
    fn fit(&mut self, device: &mut dyn Device, count: usize) -> Result<bool> {
        if count <= self.capacity {
            return Ok(false);
        }
        let capacity = count.next_power_of_two();
        let size = (self.stride * capacity) as u64;
        let new = device.create_buffer(self.kind, size, &[], false)?;
        device.destroy_buffer(std::mem::replace(&mut self.buffer, new));
        (self.capacity, self.is_old) = (capacity, true);
        Ok(true)
    }

    /// Sends a list that stays the same for many frames, if it is not there yet.
    fn keep<T: Pod>(&mut self, device: &mut dyn Device, list: &[T]) -> Result<()> {
        if std::mem::take(&mut self.is_old) { self.send(device, list) } else { Ok(()) }
    }

    fn send<T: Pod>(&self, device: &mut dyn Device, list: &[T]) -> Result<()> {
        if list.is_empty() {
            return Ok(());
        }
        device.send_buffer(self.buffer, bytemuck::cast_slice(list))
    }
}

/// A view that looks at the crowd.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lane {
    Eye,
    Cascade0,
    Cascade1,
    Cascade2,
    Cascade3,
    Mirror,
}

impl Lane {
    pub const CASCADES: [Self; 4] =
        [Self::Cascade0, Self::Cascade1, Self::Cascade2, Self::Cascade3];
}

/// What one view sees.
struct Seen {
    groups: Groups,
    settings: [Buffer; 2],
    words: Growing,
    blocks: Growing,
    order: Growing,
    numbers: Growing,
}

impl Seen {
    fn new(device: &mut dyn Device) -> Result<Self> {
        let size = size_of::<LookSettings>() as u64;
        let mut settings = || device.create_buffer(BufferKind::Uniform, size, &[], true);
        Ok(Self {
            groups: Groups::default(),
            settings: [settings()?, settings()?],
            words: Growing::new(device, BufferKind::Work, 16, 64)?,
            blocks: Growing::new(device, BufferKind::Work, 4, 64)?,
            order: Growing::new(device, BufferKind::Work, 8, 1024)?,
            numbers: Growing::new(device, BufferKind::Arguments, 2 * NUMBERS as usize, 64)?,
        })
    }
}

struct Pipelines {
    take_parts: Pipeline,
    take_poses: Pipeline,
    bend: Pipeline,
    place: Pipeline,
    look: Pipeline,
    sum: Pipeline,
    sum_blocks: Pipeline,
    write_order: Pipeline,
    write_numbers: Pipeline,
}

struct Buffers {
    settings: Buffer,
    members: Growing,
    part_news: Growing,
    pose_news: Growing,
    bones: Growing,
    rests: Growing,
    reaches: Growing,
    list: Growing,
    batches: Growing,
    parts: Growing,
    poses: Growing,
    joints: [Growing; 2],
    instances: Growing,
    places_before: Growing,
    rooms: Growing,
}

/// Where a pass finds the instances of the crowd and their joints, now and in the frame before.
#[derive(Clone, Copy)]
pub(crate) struct Instances {
    pub instances: Buffer,
    pub joints: Buffer,
    pub places_before: Buffer,
    pub joints_before: Buffer,
}

pub(crate) struct Crowd {
    pipelines: Pipelines,
    buffers: Buffers,
    lanes: Vec<Seen>,
    groups: Groups,
    known: Vec<Option<Known>>,
    free: Vec<u32>,
    places: Places,
    parts: Vec<Part>,
    /// What everybody wears at each level of detail, by his number, and the pieces of each part of that.
    looks: Vec<[Look; DETAILS]>,
    worn: Vec<Worn>,
    pieces: Vec<u8>,
    worn_places: Places,
    /// Every batch has a number for as long as it is there. They are drawn in the order of their keys.
    batches: Vec<Option<Kept>>,
    free_batches: Vec<u32>,
    numbers_of: BTreeMap<BatchKey, u32>,
    /// Parts that the graphics card does not know yet.
    changed: Vec<u32>,
    /// The parts that are drawn in this frame, one batch after the other, the batches, and where each of them begins.
    list: Vec<u32>,
    pub drawn: Vec<Batch>,
    numbers: Vec<BatchNumbers>,
    /// The batches by their numbers as they are drawn, and the place of each number in that.
    order: Vec<u32>,
    ranks: Vec<u32>,
    /// What each core has listed for this frame.
    listed: Vec<Listed>,
    rests: Vec<Affine>,
    rests_of: HashMap<Vec<u32>, u32>,
    reaches: Vec<Reach>,
    reaches_of: HashMap<MeshId, [u32; 2]>,
    members: Vec<Member>,
    /// Which of the two lists of joints is that of this frame.
    turn: usize,
    /// What the members are missing: a stance, which of its poses, and where that goes.
    missing: Vec<Missing>,
    bones: Vec<Bone>,
    /// Frames with a crowd up to now.
    frame: u64,
    count: u32,
    /// Somebody of it is in the frame that is being drawn.
    pub is_drawn: bool,
    /// What [`Self::instances`] gives is not what it was.
    pub has_moved: bool,
}

const FIRST_MEMBERS: usize = 64;
const FIRST_PARTS: usize = 2048;

impl Crowd {
    pub fn new(device: &mut dyn Device) -> Result<Self> {
        let head = include_str!("shaders/crowd.wgsl");
        let part = |name, source| Shader::parse(name, &[head, source]);
        let take = part("crowd take", include_str!("shaders/crowd_take.wgsl"))?;
        let bend = part("crowd bend", include_str!("shaders/crowd_bend.wgsl"))?;
        let place = part("crowd place", include_str!("shaders/crowd_place.wgsl"))?;
        let sources =
            [include_str!("shaders/crowd_look.wgsl"), include_str!("shaders/hidden.wgsl")];
        let look = Shader::parse("crowd look", &sources)?;
        let pipelines = Pipelines {
            take_parts: device.create_compute(&take, "take_parts")?,
            take_poses: device.create_compute(&take, "take_poses")?,
            bend: device.create_compute(&bend, "bend")?,
            place: device.create_compute(&place, "place")?,
            look: device.create_compute(&look, "look")?,
            sum: device.create_compute(&look, "sum")?,
            sum_blocks: device.create_compute(&look, "sum_blocks")?,
            write_order: device.create_compute(&look, "write_order")?,
            write_numbers: device.create_compute(&look, "write_numbers")?,
        };
        let (affine, settings) = (size_of::<Affine>(), size_of::<Settings>() as u64);
        let settings = device.create_buffer(BufferKind::Uniform, settings, &[], true)?;
        let mut work = |stride, first| Growing::new(device, BufferKind::Work, stride, first);
        let members = work(size_of::<Member>(), FIRST_MEMBERS)?;
        let part_news = work(size_of::<PartNews>(), FIRST_PARTS)?;
        let pose_news = work(size_of::<PoseNews>(), FIRST_MEMBERS)?;
        let bones = work(size_of::<Bone>(), FIRST_MEMBERS * CROWD_JOINTS)?;
        let rests = work(affine, 2 * CROWD_JOINTS)?;
        let reaches = work(size_of::<Reach>(), 1024)?;
        let list = work(4, FIRST_PARTS)?;
        let batches = work(size_of::<BatchNumbers>(), 64)?;
        let joints = affine * CROWD_JOINTS;
        let buffers = Buffers {
            settings,
            members,
            part_news,
            pose_news,
            bones,
            rests,
            reaches,
            list,
            batches,
            parts: work(size_of::<Part>(), FIRST_PARTS)?,
            poses: work(joints * POSES, FIRST_MEMBERS)?,
            joints: [work(joints, FIRST_MEMBERS)?, work(joints, FIRST_MEMBERS)?],
            instances: work(80, FIRST_PARTS)?,
            places_before: work(affine, FIRST_PARTS)?,
            rooms: work(32, FIRST_PARTS)?,
        };
        Ok(Self {
            pipelines,
            buffers,
            lanes: vec![],
            groups: Groups::default(),
            known: vec![],
            free: vec![],
            places: Places::default(),
            parts: vec![],
            looks: vec![],
            worn: vec![],
            pieces: vec![],
            worn_places: Places::default(),
            batches: vec![],
            free_batches: vec![],
            numbers_of: BTreeMap::new(),
            changed: vec![],
            list: vec![],
            drawn: vec![],
            numbers: vec![],
            order: vec![],
            ranks: vec![],
            listed: vec![],
            rests: vec![],
            rests_of: HashMap::new(),
            reaches: vec![],
            reaches_of: HashMap::new(),
            members: vec![],
            turn: 0,
            missing: vec![],
            bones: vec![],
            frame: 0,
            count: 0,
            is_drawn: false,
            has_moved: false,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Lets go of the resources of targets that are about to be destroyed.
    pub fn forget(&mut self, device: &mut dyn Device) {
        self.groups.clear(device);
        self.lanes.iter_mut().for_each(|lane| lane.groups.clear(device));
    }

    /// Takes somebody in. `rest` leads from the space of the model at rest to that of each bone, and `about` tells of each
    /// part the state of its pipeline, how many indices its mesh has and where that is. None if there is no room for him.
    pub fn add(
        &mut self,
        device: &mut dyn Device,
        rest: &[Affine],
        parts: &[CrowdPart],
        about: &[(u32, u32, &MeshBounds)],
    ) -> Result<Option<MemberId>> {
        let fits = rest.len() <= CROWD_JOINTS
            && self.parts.len() + parts.len() <= MOST_PARTS
            && self.known.len() - self.free.len() < MOST_MEMBERS
            && parts.iter().all(|part| usize::from(part.piece) < CROWD_PIECES);
        if !fits || rest.is_empty() {
            return Ok(None);
        }
        let slot = self.free.pop().unwrap_or_else(|| {
            self.known.push(None);
            self.known.len() as u32 - 1
        });
        let bits = rest.iter().flat_map(|m| m.0.into_iter().flatten().map(f32::to_bits)).collect();
        let (rests, is_old) = (&mut self.rests, &mut self.buffers.rests.is_old);
        let rest_first = *self.rests_of.entry(bits).or_insert_with(|| {
            *is_old = true;
            rests.extend(rest);
            (rests.len() - rest.len()) as u32
        });
        let first = self.places.take(parts.len() as u32);
        let end = first as usize + parts.len();
        if self.parts.len() < end {
            self.parts.resize(end, Part::NOBODY);
        }
        let (mut worn, mut used) = ([const { vec![] }; DETAILS], vec![]);
        for (at, (part, (state, indices, bounds))) in (first..).zip(parts.iter().zip(about)) {
            let (reach, reach_count) = match part.bends {
                true => self.reach_of(part.mesh, bounds).into(),
                false => (0, 0),
            };
            let (joint, offset) = part.hangs.unwrap_or((NONE, Affine::IDENTITY));
            self.parts[at as usize] = Part {
                offset,
                color: part.color,
                sphere: part.sphere,
                uv_offset: part.uv_offset,
                member: slot,
                joint,
                reach,
                reach_count,
                pad: [0; 2],
            };
            self.changed.push(at);
            let batch = Batch { mesh: part.mesh, material: part.material };
            let batch = self.batch((*state, part.material.0, part.mesh.0), batch, *indices);
            let [from, below] = part.levels.map(|level| usize::from(level).min(DETAILS));
            let levels = worn.iter_mut().take(below).skip(from);
            levels.for_each(|level| level.push((Worn { part: at, batch }, part.piece)));
            used.push(batch);
        }
        let (parts, worn) = (first..end as u32, self.wear(slot, &worn));
        let joints = rest.len() as u32;
        self.known[slot as usize] = Some(Known {
            parts,
            worn,
            used,
            joints,
            rest: rest_first,
            poses: [None; POSES],
            seen: None,
        });
        self.count += 1;
        self.make_room(device)?;
        Ok(Some(MemberId(slot)))
    }

    /// Puts what somebody wears at each level of detail into the lists of all.
    fn wear(&mut self, slot: u32, levels: &[Vec<(Worn, u8)>; DETAILS]) -> Range<u32> {
        let count = levels.iter().map(Vec::len).sum::<usize>() as u32;
        let begin = self.worn_places.take(count);
        let end = (begin + count) as usize;
        if self.worn.len() < end {
            self.worn.resize(end, Worn::default());
            self.pieces.resize(end, 0);
        }
        self.looks.resize(self.known.len(), [Look::default(); DETAILS]);
        let mut first = begin;
        for (level, look) in levels.iter().zip(&mut self.looks[slot as usize]) {
            *look = Look { first, count: level.len() as u32 };
            for (at, (worn, piece)) in (first as usize..).zip(level) {
                (self.worn[at], self.pieces[at]) = (*worn, *piece);
            }
            first += look.count;
        }
        begin..first
    }

    /// The number of a batch that one more part belongs to.
    fn batch(&mut self, key: BatchKey, batch: Batch, indices: u32) -> u32 {
        let (batches, free) = (&mut self.batches, &mut self.free_batches);
        let number = *self.numbers_of.entry(key).or_insert_with(|| {
            let number = free.pop().unwrap_or_else(|| {
                batches.push(None);
                batches.len() as u32 - 1
            });
            batches[number as usize] = Some(Kept { batch, key, indices, parts: 0 });
            number
        });
        self.batches[number as usize].iter_mut().for_each(|own| own.parts += 1);
        number
    }

    /// The spheres around what each joint of a mesh moves.
    fn reach_of(&mut self, mesh: MeshId, bounds: &MeshBounds) -> [u32; 2] {
        let (reaches, is_old) = (&mut self.reaches, &mut self.buffers.reaches.is_old);
        *self.reaches_of.entry(mesh).or_insert_with(|| {
            *is_old = true;
            let first = reaches.len() as u32;
            reaches.extend(bounds.reaches().map(|(joint, center, radius)| Reach {
                center: center.into(),
                radius,
                joint,
                pad: [0; 3],
            }));
            [first, reaches.len() as u32 - first]
        })
    }

    pub fn remove(&mut self, member: MemberId) {
        let Some(known) = self.known.get_mut(member.0 as usize).and_then(Option::take) else {
            return;
        };
        for number in known.used {
            let Some(own) = &mut self.batches[number as usize] else { continue };
            own.parts -= 1;
            if own.parts == 0 {
                self.numbers_of.remove(&own.key);
                self.batches[number as usize] = None;
                self.free_batches.push(number);
            }
        }
        for at in known.parts.clone() {
            self.parts[at as usize] = Part::NOBODY;
            self.changed.push(at);
        }
        self.places.give_back(known.parts);
        self.worn_places.give_back(known.worn);
        self.looks[member.0 as usize] = [Look::default(); DETAILS];
        self.free.push(member.0);
        self.count -= 1;
    }

    /// Makes room for everybody who is known.
    fn make_room(&mut self, device: &mut dyn Device) -> Result<()> {
        let (members, parts) = (self.known.len(), self.parts.len());
        let Buffers { poses, joints, .. } = &mut self.buffers;
        let mut grown = poses.fit(device, members)?;
        for list in joints {
            grown |= list.fit(device, members)?;
        }
        if grown {
            // What was in them is gone.
            for own in self.known.iter_mut().flatten() {
                (own.poses, own.seen) = ([None; POSES], None);
            }
        }
        if self.buffers.parts.fit(device, parts)? {
            grown = true;
            self.changed = (0..parts as u32).collect();
        }
        if grown {
            self.has_moved = true;
            self.forget(device);
        }
        Ok(())
    }

    /// Hands over what a frame has to tell, and adds the work that puts everybody where he belongs.
    pub fn begin(
        &mut self,
        device: &mut dyn Device,
        frame: &CrowdFrame,
        steps: &mut Steps,
    ) -> Result<()> {
        self.turn = 1 - self.turn;
        self.write_members(frame);
        self.ask_for_bones(frame.bones);
        self.arrange(frame.stances);
        let pose_news = self.missing.iter().map(|own| PoseNews {
            slot: own.to.0 * POSES as u32 + own.to.1 as u32,
            first: own.first,
            count: own.count,
            pad: 0,
        });
        let pose_news: Vec<_> = pose_news.collect();
        self.changed.sort_unstable();
        self.changed.dedup();
        let news =
            |slot: &u32| PartNews { part: self.parts[*slot as usize], slot: *slot, pad: [0; 3] };
        let part_news: Vec<_> = self.changed.iter().map(news).collect();
        self.changed.clear();
        let settings = Settings {
            counts: [
                self.members.len() as u32,
                self.list.len() as u32,
                part_news.len() as u32,
                pose_news.len() as u32,
            ],
            sizes: [CROWD_JOINTS as u32, 0, 0, 0],
        };
        let own = &mut self.buffers;
        let grown = own.members.fit(device, self.members.len())?
            | own.part_news.fit(device, part_news.len())?
            | own.pose_news.fit(device, pose_news.len())?
            | own.bones.fit(device, self.bones.len())?
            | own.rests.fit(device, self.rests.len())?
            | own.reaches.fit(device, self.reaches.len())?
            | own.list.fit(device, self.list.len())?
            | own.batches.fit(device, self.numbers.len())?;
        for list in [&mut own.instances, &mut own.places_before, &mut own.rooms] {
            self.has_moved |= list.fit(device, self.list.len())?;
        }
        let grown = grown | self.has_moved;
        device.write_buffer(own.settings, bytemuck::bytes_of(&settings))?;
        own.members.send(device, &self.members)?;
        own.part_news.send(device, &part_news)?;
        own.pose_news.send(device, &pose_news)?;
        own.bones.send(device, &self.bones)?;
        own.rests.keep(device, &self.rests)?;
        own.reaches.keep(device, &self.reaches)?;
        own.list.send(device, &self.list)?;
        own.batches.send(device, &self.numbers)?;
        if grown {
            self.forget(device);
        }

        let own = &self.buffers;
        let [now, before] = [self.turn, 1 - self.turn].map(|turn| own.joints[turn].buffer);
        let common = [own.settings, own.members.buffer];
        let with = |more: &[Buffer]| -> Vec<Resource> {
            common.iter().chain(more).map(|buffer| Resource::Buffer(*buffer)).collect()
        };
        let take = with(&[
            own.part_news.buffer,
            own.parts.buffer,
            own.pose_news.buffer,
            own.bones.buffer,
            own.poses.buffer,
        ]);
        let bend = with(&[own.poses.buffer, own.rests.buffer, now, before]);
        let place = with(&[
            own.parts.buffer,
            now,
            before,
            own.reaches.buffer,
            own.instances.buffer,
            own.places_before.buffer,
            own.rooms.buffer,
            own.list.buffer,
        ]);
        let take = self.groups.get(device, self.pipelines.take_parts, &take)?;
        let bend = self.groups.get(device, self.pipelines.bend, &bend)?;
        let place = self.groups.get(device, self.pipelines.place, &place)?;
        let [members, parts, part_news, pose_news] = settings.counts;
        let people = [
            (self.pipelines.take_parts, take, part_news.div_ceil(32)),
            (self.pipelines.take_poses, take, pose_news.div_ceil(8)),
            (self.pipelines.bend, bend, members.div_ceil(8)),
        ];
        let things = [(self.pipelines.place, place, parts.div_ceil(32))];
        for (name, work) in [("crowd", &people[..]), ("crowd parts", &things)] {
            let work = work.iter().filter(|(.., across)| *across > 0);
            let dispatches = work.map(|(pipeline, bindings, across)| Dispatch {
                pipeline: *pipeline,
                bindings: *bindings,
                groups: [*across, 1],
            });
            steps.compute(name, dispatches);
        }
        Ok(())
    }

    fn write_members(&mut self, frame: &CrowdFrame) {
        let nobody = Member {
            place: Affine::IDENTITY,
            place_before: Affine::IDENTITY,
            first_joint: 0,
            joints: 0,
            poses: [0; 2],
            share: 0.0,
            rest: 0,
            is_new: 0,
            pad: 0,
        };
        self.members.clear();
        self.members.resize(self.known.len(), nobody);
        self.missing.clear();
        self.frame += 1;
        let mut bones = 0;
        for (at, stance) in (0..).zip(frame.stances) {
            let slot = stance.member.0;
            let Some(Some(known)) = self.known.get_mut(slot as usize) else { continue };
            let first_pose = slot * POSES as u32;
            let poses = known.find(stance.poses);
            for (pose, (place, is_missing)) in (0..).zip(poses) {
                if is_missing {
                    let (to, count) = ((slot, place), known.joints);
                    self.missing.push(Missing { stance: at, pose, to, first: bones, count });
                    bones += count;
                }
            }
            self.members[slot as usize] = Member {
                place: stance.place,
                place_before: stance.place_before,
                first_joint: slot * CROWD_JOINTS as u32,
                joints: known.joints,
                poses: poses.map(|(place, _)| first_pose + place as u32),
                share: stance.share,
                rest: known.rest,
                is_new: u32::from(known.seen != Some(self.frame - 1)),
                pad: 0,
            };
            known.seen = Some(self.frame);
        }
    }

    /// Gets the bones of the poses that are missing.
    fn ask_for_bones(&mut self, bones: &dyn CrowdBones) {
        let all = self.missing.last().map_or(0, |last| last.first + last.count);
        self.bones.resize(all as usize, Bone::default());
        let mut rest = &mut self.bones[..];
        let work = self
            .missing
            .iter()
            .map(|own| (own, rest.split_off_mut(..own.count as usize).unwrap_or_default()));
        let work: Vec<_> = work.collect();
        work.into_par_iter().with_min_len(64).for_each(|(own, to)| {
            bones.write(own.stance as usize, own.pose as usize, to);
        });
    }

    /// Lists the parts that are drawn in this frame, one batch after the other. Batches of which there is none do not get
    /// to the graphics card.
    fn arrange(&mut self, stances: &[Stance]) {
        // The batches as they are drawn, and where each of them comes.
        self.order.clear();
        self.ranks.clear();
        self.ranks.resize(self.batches.len(), 0);
        for number in self.numbers_of.values() {
            if self.batches[*number as usize].is_some() {
                self.ranks[*number as usize] = self.order.len() as u32;
                self.order.push(*number);
            }
        }
        // Each core sorts what some of them wear, and then their lists are joined.
        self.listed.resize_with(stances.len().div_ceil(LISTED), Listed::default);
        let (looks, worn, pieces) = (&self.looks, &self.worn, &self.pieces);
        let (ranks, batches) = (&self.ranks, self.order.len());
        stances.par_chunks(LISTED).zip(&mut self.listed).for_each(|(stances, listed)| {
            listed.chosen.clear();
            for own in stances {
                let Some(looks) = looks.get(own.member.0 as usize) else { continue };
                let Look { first, count } = looks[usize::from(own.level).min(DETAILS - 1)];
                let all = first as usize..(first + count) as usize;
                if own.hidden == 0 {
                    listed.chosen.extend_from_slice(&worn[all]);
                } else {
                    let worn = worn[all.clone()].iter().zip(&pieces[all]);
                    let seen = worn.filter(|(_, piece)| own.hidden >> **piece & 1 == 0);
                    listed.chosen.extend(seen.map(|(worn, _)| *worn));
                }
            }
            listed.sort(ranks, batches);
        });
        self.numbers.clear();
        self.drawn.clear();
        self.list.clear();
        for (rank, number) in self.order.iter().enumerate() {
            let Some(own) = &self.batches[*number as usize] else { continue };
            let first = self.list.len() as u32;
            self.listed.iter().for_each(|some| self.list.extend_from_slice(some.of(rank)));
            let count = self.list.len() as u32 - first;
            if count > 0 {
                self.numbers.push(BatchNumbers { first, count, indices: own.indices, pad: 0 });
                self.drawn.push(own.batch);
            }
        }
    }

    /// Adds the work that finds what a view sees: its number, world to clip space, and the tiles for what is hidden.
    pub fn look(
        &mut self,
        device: &mut dyn Device,
        lane: usize,
        view: &Mat4,
        tiles: Option<&Tiles>,
        round: Round,
        steps: &mut Steps,
    ) -> Result<()> {
        while self.lanes.len() <= lane {
            self.lanes.push(Seen::new(device)?);
        }
        let parts = self.list.len();
        let (batches, words) = (self.drawn.len(), parts / 32 + 1);
        let blocks = words.div_ceil(BLOCK as usize);
        let own = &mut self.lanes[lane];
        let grown = own.words.fit(device, words)?
            | own.blocks.fit(device, blocks + 1)?
            | own.order.fit(device, parts)?
            | own.numbers.fit(device, batches)?;
        if grown {
            own.groups.clear(device);
        }
        let own = &mut self.lanes[lane];
        let [x, y, z, w] = view.transpose().to_cols_array_2d().map(Vec4::from_array);
        let (tiles_view, picture, levels) = tiles.map_or_else(Default::default, Tiles::told);
        let settings = LookSettings {
            view_projection: tiles_view,
            picture,
            counts: [parts as u32, batches as u32, words as u32, round as u32],
            levels,
            planes: [w + x, w - x, w + y, w - y, z, w - z].map(|plane| plane.to_array()),
        };
        let values = own.settings[round as usize];
        device.write_buffer(values, bytemuck::bytes_of(&settings))?;
        let buffers = &self.buffers;
        let resources = [
            values,
            buffers.rooms.buffer,
            buffers.batches.buffer,
            // Something has to be there, and nobody looks at it without tiles.
            tiles.map_or(buffers.batches.buffer, Tiles::buffer),
            own.words.buffer,
            own.blocks.buffer,
            own.order.buffer,
            own.numbers.buffer,
        ];
        let resources = resources.map(Resource::Buffer);
        let bindings = own.groups.get(device, self.pipelines.look, &resources)?;
        let words = words as u32;
        let work = [
            (self.pipelines.look, words.div_ceil(8)),
            (self.pipelines.sum, blocks as u32),
            (self.pipelines.sum_blocks, 1),
            (self.pipelines.write_order, words.div_ceil(16)),
            (self.pipelines.write_numbers, (batches as u32).div_ceil(16)),
        ];
        let work = work.into_iter().filter(|(_, across)| *across > 0);
        let dispatches: Vec<_> = work
            .map(|(pipeline, across)| Dispatch { pipeline, bindings, groups: [across, 1] })
            .collect();
        steps.compute("crowd look", dispatches);
        Ok(())
    }

    /// Where the draws of a view find their instances, and the numbers of the first batch of a round.
    pub fn draws(&self, lane: usize, round: Round) -> Option<(Buffer, Buffer, u32)> {
        let own = self.lanes.get(lane)?;
        let first = round as u32 * self.drawn.len() as u32 * NUMBERS;
        Some((own.order.buffer, own.numbers.buffer, first))
    }

    pub fn instances(&self) -> Instances {
        let Buffers { instances, joints, places_before, .. } = &self.buffers;
        Instances {
            instances: instances.buffer,
            joints: joints[self.turn].buffer,
            places_before: places_before.buffer,
            joints_before: joints[1 - self.turn].buffer,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_poses_that_are_not_there_have_to_be_told() {
        let mut known = Known {
            parts: 0..0,
            worn: 0..0,
            used: vec![],
            joints: 1,
            rest: 0,
            poses: [None; 2],
            seen: None,
        };
        let mut told = |from: u64, to: u64| known.find([from, to]);
        assert_eq!(told(7, 7), [(0, true), (0, false)]);
        assert_eq!(told(7, 8), [(0, false), (1, true)]);
        assert_eq!(told(7, 8), [(0, false), (1, false)]);
        // The new one takes the place of the one that is over.
        assert_eq!(told(8, 9), [(1, false), (0, true)]);
        assert_eq!(told(20, 21), [(0, true), (1, true)]);
        // Back to the one before.
        assert_eq!(told(19, 20), [(1, true), (0, false)]);
    }

    #[test]
    fn what_some_people_wear_is_sorted_by_batch_and_keeps_its_order() {
        // The batch with number 0 comes last, and nobody has a part of number 3.
        let ranks = [3, 0, 2, 1];
        let worn = [(10, 0), (11, 2), (12, 1), (13, 0), (14, 2), (15, 1)];
        let chosen = worn.map(|(part, batch)| Worn { part, batch }).to_vec();
        let mut listed = Listed { chosen, ..Listed::default() };
        listed.sort(&ranks, 4);
        let all = [0, 1, 2, 3].map(|rank| listed.of(rank).to_vec());
        assert_eq!(all, [vec![12, 15], vec![], vec![11, 14], vec![10, 13]]);
        listed.chosen.clear();
        listed.sort(&ranks, 4);
        assert!((0..4).all(|rank| listed.of(rank).is_empty()));
    }

    #[test]
    fn places_that_are_given_back_are_taken_again() {
        let mut places = Places::default();
        let [a, b, c] = [5, 7, 3].map(|count| places.take(count));
        assert_eq!(([a, b, c], places.end), ([0, 5, 12], 15));
        places.give_back(5..12);
        assert_eq!((places.take(4), places.take(3), places.take(1)), (5, 9, 15));
        // Those that touch each other are one again.
        places.give_back(0..5);
        places.give_back(9..12);
        places.give_back(5..9);
        assert_eq!((places.take(12), places.end), (0, 16));
    }
}
