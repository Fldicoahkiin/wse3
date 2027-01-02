//! People whom the graphics card puts together look as if the processor had done it.

use glam::{Affine3A, Mat3, Quat, Vec3};
use openwarband_render::{
    Affine, Api, Bone, CROWD_JOINTS, Camera, CrowdBones, CrowdFrame, CrowdPart, DeviceOptions,
    Draw, Effects, Frame, Indices, JointRange, Layer, Light, LightKind, Material, MaterialId,
    MemberId, MeshData, MeshId, Output, Previous, Renderer, Shadows, Stance, TargetDesc,
    TargetFormat, TargetId, ToneCurve, Vertex,
};

const SIZE: [u32; 2] = [320, 200];
/// Heights of the three bones of somebody, one on top of the other.
const BONES: [f32; 3] = [0.0, 0.6, 1.2];
const SWORD: u8 = 2;

macro_rules! on_each_backend {
    ($($name:ident)*) => {
        mod vulkan {
            $(#[test] #[ignore = "needs a graphics card"]
            fn $name() { super::$name(openwarband_render::Api::Vulkan) })*
        }
        #[cfg(windows)]
        mod d3d11 {
            $(#[test] #[ignore = "needs a graphics card"]
            fn $name() { super::$name(openwarband_render::Api::Direct3d11) })*
        }
    };
}
on_each_backend! {
    a_crowd_looks_as_if_everybody_had_been_drawn_by_himself
    a_crowd_throws_the_shadows_of_everybody_in_it
    whoever_leaves_is_gone_and_others_take_his_place
    somebody_who_does_not_fit_in_is_not_taken
}

/// The sides of a box, in slices from bottom to top. Each corner follows the bones above and below it.
fn column(half: f32, low: f32, high: f32, slices: u16, bends: bool) -> (Vec<Vertex>, Vec<u16>) {
    let (mut vertices, mut indices) = (vec![], vec![]);
    for slice in 0..=slices {
        let z = low + (high - low) * f32::from(slice) / f32::from(slices);
        let above = BONES.iter().position(|bone| *bone > z).unwrap_or(2).max(1);
        let share = ((z - BONES[above - 1]) / 0.6).clamp(0.0, 1.0);
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            vertices.push(Vertex {
                position: [x * half, y * half, z],
                normal: Vec3::new(x, y, 0.0).normalize().into(),
                tangent: [0.0; 4],
                uv: [0.0; 2],
                color: [255, 200, 160, 255],
                joints: [above as u16 - 1, above as u16, 0, 0],
                weights: if bends { [1.0 - share, share, 0.0, 0.0] } else { [0.0; 4] },
            });
        }
    }
    for slice in 0..slices {
        for side in 0..4 {
            let [a, b] = [slice * 4 + side, slice * 4 + (side + 1) % 4];
            indices.extend([a, b, b + 4, a, b + 4, a + 4]);
        }
    }
    let top = slices * 4;
    indices.extend([top, top + 1, top + 2, top, top + 2, top + 3]);
    (vertices, indices)
}

/// Somebody in the test: where he is, and his bones in a pose.
#[derive(Clone)]
struct Person {
    member: Option<MemberId>,
    place: Vec3,
    fast: Vec3,
    hides_sword: bool,
    level: u8,
}

impl Person {
    fn new(n: usize) -> Self {
        let [x, y] = [n % 20, n / 20].map(|at| at as f32);
        let turn = n as f32 * 1.7;
        Self {
            member: None,
            place: Vec3::new((x - 9.5) * 1.3 + (y * 0.37).sin(), y * 1.9, 0.0),
            fast: Vec3::new(turn.sin(), turn.cos(), 0.0) * 0.06,
            hides_sword: n.is_multiple_of(3),
            level: [0, 1, 0, 2][n % 4],
        }
    }

    fn at(&self, frame: u32, n: usize) -> Affine3A {
        let turn = Mat3::from_rotation_z(n as f32 * 0.9 + frame as f32 * 0.05);
        let size = 0.9 + (n % 5) as f32 * 0.05;
        Affine3A::from_mat3_translation(turn * size, self.place + self.fast * frame as f32)
    }

    /// His bones in one of his poses, as seen from where he is.
    fn bones(n: usize, pose: u32) -> [Affine3A; 3] {
        let bend = |bone: u32| {
            let angle = ((n as f32 * 0.7 + pose as f32 * 1.1 + bone as f32).sin()) * 0.35;
            Affine3A::from_rotation_translation(
                Quat::from_rotation_x(angle),
                Vec3::Z * if bone == 0 { 0.0 } else { 0.6 },
            )
        };
        let root = bend(0);
        let middle = root * bend(1);
        [root, middle, middle * bend(2)]
    }
}

fn rest() -> [Affine3A; 3] {
    BONES.map(|z| Affine3A::from_translation(Vec3::Z * -z))
}

fn mix(a: &Affine3A, b: &Affine3A, share: f32) -> Affine3A {
    let to = |a: glam::Vec3A, b: glam::Vec3A| a.lerp(b, share);
    let (m, n) = (&a.matrix3, &b.matrix3);
    Affine3A {
        matrix3: glam::Mat3A::from_cols(
            to(m.x_axis, n.x_axis),
            to(m.y_axis, n.y_axis),
            to(m.z_axis, n.z_axis),
        ),
        translation: to(a.translation, b.translation),
    }
}

/// A mesh with the sphere around it.
#[derive(Clone, Copy)]
struct Shape {
    mesh: MeshId,
    sphere: [f32; 4],
}

/// The bones of everybody in the poses from this one on.
struct Bones(u32);

impl CrowdBones for Bones {
    fn write(&self, stance: usize, pose: usize, to: &mut [Bone]) {
        let bones = Person::bones(stance, self.0 + pose as u32);
        let bones =
            bones.map(|own| Bone::new(Quat::from_mat3a(&own.matrix3), own.translation.into()));
        to.copy_from_slice(&bones);
    }
}

struct Field {
    renderer: Renderer,
    target: TargetId,
    fine: Shape,
    coarse: Shape,
    hat: Shape,
    sword: Shape,
    cloth: MaterialId,
    iron: MaterialId,
    still: Vec<Draw>,
    shadows: Option<Shadows>,
}

/// Steps between two poses.
const TAKES: u32 = 2;

/// The pose before a frame and the one behind it, and how far it is from the one to the other.
fn poses(frame: u32) -> (u32, f32) {
    (frame / TAKES, (frame % TAKES) as f32 / TAKES as f32)
}

impl Field {
    fn new(api: Api, shaded: bool) -> Self {
        let options = DeviceOptions { api, validation: true, steady: true, ..Default::default() };
        let mut renderer = Renderer::new(&options).unwrap();
        assert!(renderer.adapter().validation, "{api:?} validation is not on, see README.md");
        let desc = TargetDesc { size: SIZE, format: TargetFormat::Rgba8, shared: false };
        let target = renderer.create_target(&desc).unwrap();
        let mut shape = |(vertices, indices): (Vec<Vertex>, Vec<u16>)| {
            let ends = vertices.iter().map(|own| Vec3::from(own.position));
            let low = ends.clone().reduce(Vec3::min).unwrap();
            let center = (low + ends.clone().reduce(Vec3::max).unwrap()) * 0.5;
            let radius = ends.map(|own| own.distance(center)).fold(0.0, f32::max);
            let data =
                MeshData { vertices: &vertices, indices: Indices::U16(&indices), dynamic: false };
            let mesh = renderer.create_mesh(&data).unwrap();
            Shape { mesh, sphere: center.extend(radius).into() }
        };
        let fine = shape(column(0.22, 0.0, 1.5, 9, true));
        let coarse = shape(column(0.22, 0.0, 1.5, 1, true));
        let hat = shape(column(0.28, 0.0, 0.25, 1, false));
        let sword = shape(column(0.04, 0.0, 1.1, 1, false));
        let block = shape(column(1.0, 0.0, 1.0, 1, false));
        let mut material = |color: [f32; 4], two_sided: bool| {
            let material = Material { color, two_sided, ..Material::default() };
            renderer.create_material(&material).unwrap()
        };
        let cloth = material([0.8, 0.3, 0.2, 1.0], false);
        let iron = material([0.5, 0.5, 0.6, 1.0], true);
        let earth = material([0.3, 0.4, 0.2, 1.0], true);
        let stands = |x: f32, y: f32, size: Vec3| Draw {
            mesh: block.mesh,
            material: earth,
            transform: Affine3A::from_scale_rotation_translation(
                size,
                Quat::IDENTITY,
                Vec3::new(x, y, if size.z < 0.2 { -size.z } else { 0.0 }),
            )
            .into(),
            color: [1.0; 4],
            joints: JointRange::default(),
            uv_offset: [0.0; 2],
        };
        let still = vec![
            stands(0.0, 15.0, Vec3::new(60.0, 60.0, 0.1)),
            // It hides those behind it.
            stands(-3.0, 9.0, Vec3::new(3.0, 0.2, 3.0)),
        ];
        let shadows = shaded.then(|| Shadows { resolution: 1024, ..Shadows::default() });
        Self { renderer, target, fine, coarse, hat, sword, cloth, iron, still, shadows }
    }

    /// What everybody has: his body at two levels of detail, a hat on his head and a sword at his side.
    fn parts(&self) -> [CrowdPart; 4] {
        let hangs = |joint: u32, x: f32, z: f32| {
            Some((joint, Affine3A::from_translation(Vec3::new(x, 0.0, z)).into()))
        };
        let part = |shape: Shape, material: MaterialId, piece: u8| CrowdPart {
            mesh: shape.mesh,
            material,
            hangs: None,
            bends: false,
            color: [1.0, 0.9, 0.8, 1.0],
            uv_offset: [0.0; 2],
            sphere: shape.sphere,
            levels: [0, 255],
            piece,
        };
        [
            CrowdPart { bends: true, levels: [0, 1], ..part(self.fine, self.cloth, 0) },
            CrowdPart { bends: true, levels: [1, 255], ..part(self.coarse, self.cloth, 0) },
            CrowdPart { hangs: hangs(2, 0.0, 1.5), ..part(self.hat, self.iron, 1) },
            CrowdPart { hangs: hangs(1, 0.3, 0.5), ..part(self.sword, self.iron, SWORD) },
        ]
    }

    fn join(&mut self, people: &mut [Person]) {
        let (rest, parts) = (rest().map(Affine::from), self.parts());
        for person in people.iter_mut().filter(|person| person.member.is_none()) {
            person.member = self.renderer.add_member(&rest, &parts).unwrap();
            assert!(person.member.is_some());
        }
    }

    fn eye() -> Vec3 {
        Vec3::new(0.0, -9.0, 5.0)
    }

    fn frame<'a>(
        draws: &'a [Draw],
        lights: &'a [Light],
        time: u32,
        shadows: Option<Shadows>,
    ) -> Frame<'a> {
        let (eye, aspect) = (Self::eye(), SIZE[0] as f32 / SIZE[1] as f32);
        let to = Vec3::new(0.0, 12.0, 0.0);
        let camera = Camera::look_at(eye, to, 50f32.to_radians(), aspect, 0.1, 200.0);
        let effects = Effects { shadows, temporal_antialiasing: true, ..Effects::NONE };
        Frame {
            sky: [0.3; 3],
            ground: [0.1; 3],
            lights,
            effects,
            output: Output { tone_curve: ToneCurve::None, ..Output::default() },
            draws,
            index: time,
            time: time as f32 / 60.0,
            occlusion_culling: true,
            ..Frame::new(camera)
        }
    }

    fn sun() -> [Light; 1] {
        [Light {
            kind: LightKind::Directional,
            place: [-0.4, -0.5, 0.8],
            color: [2.0; 3],
            range: 0.0,
            casts_shadow: true,
        }]
    }

    /// The picture of a moment with everything drawn by itself, and how everything moves. Whoever is new stood in the same
    /// pose before.
    fn by_hand(&mut self, people: &[Person], time: u32, all_new: bool) -> [Vec<u8>; 2] {
        let mut draws = self.still.clone();
        let mut before: Vec<_> = draws.iter().map(|draw| draw.transform).collect();
        let (mut joints, mut joints_before) = (vec![], vec![]);
        let parts = self.parts();
        for (n, person) in people.iter().enumerate() {
            let first = joints.len() as u32;
            let pose = |time: u32| {
                let (pose, share) = poses(time);
                let [a, b] = [pose, pose + 1].map(|pose| Person::bones(n, pose));
                let bones = [0, 1, 2].map(|bone| mix(&a[bone], &b[bone], share));
                let rest = rest();
                [0, 1, 2].map(|bone| bones[bone] * rest[bone])
            };
            let now = pose(time);
            let was = if all_new { now } else { pose(time.saturating_sub(1)) };
            let (place, place_was) = (person.at(time, n), person.at(time.saturating_sub(1), n));
            joints.extend(now.map(Affine::from));
            joints_before.extend(was.map(Affine::from));
            for part in &parts {
                let hangs = |place: &Affine3A, joints: &[Affine3A; 3]| match &part.hangs {
                    None => *place,
                    Some((joint, offset)) => {
                        let Affine([x, y, z]) = *offset;
                        let moved = Affine3A::from_translation(Vec3::new(x[3], y[3], z[3]));
                        *place * (joints[*joint as usize] * moved)
                    }
                };
                let transform = hangs(&place, &now);
                let hidden = part.piece == SWORD && person.hides_sword;
                if hidden || !(part.levels[0]..part.levels[1]).contains(&person.level) {
                    continue;
                }
                draws.push(Draw {
                    mesh: part.mesh,
                    material: part.material,
                    transform: transform.into(),
                    color: part.color,
                    joints: if part.bends {
                        JointRange { first, count: 3 }
                    } else {
                        JointRange::default()
                    },
                    uv_offset: part.uv_offset,
                });
                before.push(hangs(&place_was, &was).into());
            }
        }
        let sun = Self::sun();
        let previous = Some(Previous { transforms: &before, joints: &joints_before });
        let frame =
            Frame { joints: &joints, previous, ..Self::frame(&draws, &sun, time, self.shadows) };
        self.look(&frame)
    }

    /// The same with the people as a crowd.
    fn as_crowd(&mut self, people: &[Person], time: u32) -> [Vec<u8>; 2] {
        let (pose, share) = poses(time);
        let stance = |(n, person): (usize, &Person)| Stance {
            member: person.member.unwrap(),
            place: person.at(time, n).into(),
            place_before: person.at(time.saturating_sub(1), n).into(),
            poses: [pose, pose + 1].map(u64::from),
            share,
            hidden: u64::from(person.hides_sword) << SWORD,
            level: person.level,
        };
        let stances: Vec<_> = people.iter().enumerate().map(stance).collect();
        let crowd = CrowdFrame { stances: &stances, bones: &Bones(pose) };
        let (sun, still) = (Self::sun(), self.still.clone());
        let before: Vec<_> = still.iter().map(|draw| draw.transform).collect();
        let previous = Some(Previous { transforms: &before, joints: &[] });
        let frame =
            Frame { crowd: Some(crowd), previous, ..Self::frame(&still, &sun, time, self.shadows) };
        self.look(&frame)
    }

    fn look(&mut self, frame: &Frame) -> [Vec<u8>; 2] {
        self.renderer.render(self.target, frame).unwrap();
        let picture = self.renderer.read(self.target).unwrap();
        [picture, self.renderer.read_layer(self.target, Layer::Motion).unwrap()]
    }

    fn end(mut self) {
        assert_eq!(self.renderer.messages(), [""; 0]);
    }
}

/// How many bytes of two pictures differ, and how many of them by more than can be seen.
fn apart(a: &[u8], b: &[u8]) -> (usize, usize) {
    let differences = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).filter(|apart| *apart > 0);
    differences.fold((0, 0), |(all, far), apart| (all + 1, far + usize::from(apart > 8)))
}

/// The turn of a bone is rounded on the way to the graphics card, by less than a tenth of a millimetre at the end of an arm.
/// Where an edge goes right through the middle of a pixel, that decides who gets it.
const FEW: usize = (SIZE[0] * SIZE[1]) as usize / 500;

/// How many pixels do not move the same way, from images of two half floats for each.
fn moves_apart(a: &[u8], b: &[u8]) -> usize {
    let value = |own: &[u8; 2]| {
        let bits = u16::from_le_bytes(*own);
        let size = f32::from(1024 + (bits & 1023)) * 2f32.powi(i32::from(bits >> 10 & 31) - 25);
        if bits >> 15 == 1 { -size } else { size }
    };
    let [a, b] = [a, b].map(|own| own.as_chunks::<2>().0.iter().map(value));
    a.zip(b).filter(|(a, b)| (a - b).abs() > 1e-4).count()
}

fn a_crowd_looks_as_if_everybody_had_been_drawn_by_himself(api: Api) {
    let mut people: Vec<_> = (0..300).map(Person::new).collect();
    let [mut usual, mut crowd] = [Field::new(api, false), Field::new(api, false)];
    crowd.join(&mut people);
    let empty = Field::new(api, false).by_hand(&[], 0, true)[0].clone();
    for time in 0..7 {
        let [wanted, moves] = usual.by_hand(&people, time, time == 0);
        let [got, got_moves] = crowd.as_crowd(&people, time);
        let (count, far) = apart(&wanted, &got);
        let moved = moves_apart(&moves, &got_moves);
        println!("{time}: {count} bytes, {far} of them far, {moved} pixels move otherwise");
        assert!(far < FEW && count * 50 < got.len(), "the picture at {time}");
        assert!(moved < FEW, "how everything moves at {time}");
        assert!(apart(&empty, &got).0 * 10 > got.len(), "there are people to be seen");
    }
    [usual, crowd].into_iter().for_each(Field::end);
}

/// A shadow on the one who throws it hangs on the last bits of where he is. So it is held against what comes of it if
/// everybody stands a twentieth of a millimetre beside his place.
fn a_crowd_throws_the_shadows_of_everybody_in_it(api: Api) {
    let mut people: Vec<_> = (0..300).map(Person::new).collect();
    let mut beside = people.clone();
    beside.iter_mut().for_each(|person| person.place += Vec3::splat(5e-5));
    let [mut usual, mut other, mut crowd] = [(); 3].map(|()| Field::new(api, true));
    crowd.join(&mut people);
    let bare = Field::new(api, false).by_hand(&people, 0, true)[0].clone();
    for time in 0..4 {
        let [wanted, _] = usual.by_hand(&people, time, time == 0);
        let (usual_noise, _) = apart(&wanted, &other.by_hand(&beside, time, time == 0)[0]);
        let [got, _] = crowd.as_crowd(&people, time);
        let (count, far) = apart(&wanted, &got);
        println!("{time}: {count} bytes, {far} of them far, {usual_noise} beside");
        assert!(count <= usual_noise + FEW, "the picture at {time}");
        assert!(time > 0 || apart(&bare, &got).0 * 10 > got.len(), "there are shadows to be seen");
    }
    [usual, other, crowd].into_iter().for_each(Field::end);
}

fn whoever_leaves_is_gone_and_others_take_his_place(api: Api) {
    let mut people: Vec<_> = (0..120).map(Person::new).collect();
    let [mut usual, mut crowd] = [Field::new(api, false), Field::new(api, false)];
    crowd.join(&mut people);
    // Each picture also holds something of the one before.
    usual.by_hand(&people, 0, true);
    crowd.as_crowd(&people, 0);
    for person in people.iter().step_by(2) {
        crowd.renderer.remove_member(person.member.unwrap());
    }
    // Those who stay have other numbers now, and others come in places that have got free, and beyond those.
    let mut left: Vec<_> = people.iter().skip(1).step_by(2).cloned().collect();
    left.extend((120..260).map(Person::new));
    crowd.join(&mut left);
    let (wanted, got) = (usual.by_hand(&left, 1, true), crowd.as_crowd(&left, 1));
    let (count, far) = apart(&wanted[0], &got[0]);
    assert!(far < FEW && count * 50 < got[0].len(), "{count} bytes, {far} of them far");
    for person in &left {
        crowd.renderer.remove_member(person.member.unwrap());
    }
    let (wanted, got) = (usual.by_hand(&[], 2, true), crowd.as_crowd(&[], 2));
    let (count, far) = apart(&wanted[0], &got[0]);
    assert!(far == 0 && count < FEW, "{count} bytes, {far} of them far");
    [usual, crowd].into_iter().for_each(Field::end);
}

fn somebody_who_does_not_fit_in_is_not_taken(api: Api) {
    let mut field = Field::new(api, false);
    let parts = field.parts();
    let joints = |count: usize| vec![Affine::IDENTITY; count];
    assert_eq!(field.renderer.add_member(&joints(CROWD_JOINTS + 1), &parts).unwrap(), None);
    // The body has vertices that follow the third bone.
    assert_eq!(field.renderer.add_member(&joints(2), &parts).unwrap(), None);
    let glass = Material { alpha: openwarband_render::Alpha::Blend, ..Material::default() };
    let glass = field.renderer.create_material(&glass).unwrap();
    assert!(!field.renderer.fits_crowd(glass) && field.renderer.fits_crowd(field.cloth));
    let clear = CrowdPart { material: glass, ..parts[2].clone() };
    assert_eq!(field.renderer.add_member(&joints(3), &[clear]).unwrap(), None);
    assert!(field.renderer.add_member(&joints(3), &parts).unwrap().is_some());
    field.end();
}
