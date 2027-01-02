//! Shadows of people from a picture of each of them, and those of a scene from one map, lie where cascades have them.

use glam::{Affine3A, Mat3, Vec3};
use openwarband_render::{
    Api, Camera, DeviceOptions, Draw, Effects, Frame, Indices, JointRange, Light, LightKind,
    Material, MaterialId, MeshData, MeshId, Output, PixelFormat, Renderer, Shade, Shades, Shadows,
    SunMapDesc, TargetDesc, TargetFormat, TargetId, TextureId, TextureSource, TextureUse,
    ToneCurve, Vertex,
};

const SIZE: [u32; 2] = [400, 300];
const SUN: Vec3 = Vec3::new(-0.5, 0.35, 0.8);
const EDGE: u32 = 256;
/// Nothing but the point that is asked for.
const SHARP: [[f32; 2]; 4] = [[0.0; 2]; 4];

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
    a_picture_of_somebody_lays_his_shadow_where_cascades_have_it
    a_picture_stays_and_goes_with_him_until_it_has_another_name
    a_map_of_the_scene_has_the_shadows_that_cascades_have
    a_sheet_is_as_dark_as_its_texture_says
    no_shade_falls_on_people
}

struct Yard {
    renderer: Renderer,
    target: TargetId,
    block: MeshId,
    earth: MaterialId,
    /// Shows its colour, whatever light there is.
    cloth: MaterialId,
}

impl Yard {
    fn new(api: Api) -> Self {
        let options = DeviceOptions { api, validation: true, steady: true, ..Default::default() };
        let mut renderer = Renderer::new(&options).unwrap();
        assert!(renderer.adapter().validation, "{api:?} validation is not on, see README.md");
        let desc = TargetDesc { size: SIZE, format: TargetFormat::Rgba8, shared: false };
        let target = renderer.create_target(&desc).unwrap();
        // A block around its middle, a metre long each way.
        let (mut vertices, mut indices) = (vec![], vec![]);
        for (axis, side) in
            [Vec3::X, Vec3::Y, Vec3::Z].into_iter().flat_map(|a| [(a, 1.0), (a, -1.0)])
        {
            let (normal, along) = (axis * side, axis.any_orthonormal_vector());
            let beside = normal.cross(along);
            let first = vertices.len() as u16;
            for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                vertices.push(Vertex {
                    position: (normal * 0.5 + along * a + beside * b).into(),
                    normal: normal.into(),
                    tangent: [0.0; 4],
                    uv: [0.0; 2],
                    color: [255; 4],
                    joints: [0; 4],
                    weights: [0.0; 4],
                });
            }
            indices.extend([0, 1, 2, 0, 2, 3].map(|at| first + at));
        }
        let data =
            MeshData { vertices: &vertices, indices: Indices::U16(&indices), dynamic: false };
        let block = renderer.create_mesh(&data).unwrap();
        let earth = Material { color: [0.6, 0.6, 0.6, 1.0], ..Material::default() };
        let earth = renderer.create_material(&earth).unwrap();
        let cloth = Material { color: [1.0, 0.0, 0.0, 1.0], unlit: true, ..Material::default() };
        let cloth = renderer.create_material(&cloth).unwrap();
        Self { renderer, target, block, earth, cloth }
    }

    fn stands(&self, material: MaterialId, at: Vec3, size: Vec3) -> Draw {
        let at = at + Vec3::Z * size.z / 2.0;
        Draw {
            mesh: self.block,
            material,
            transform: Affine3A::from_mat3_translation(Mat3::from_diagonal(size), at).into(),
            color: [1.0; 4],
            joints: JointRange::default(),
            uv_offset: [0.0; 2],
        }
    }

    fn ground(&self) -> Draw {
        self.stands(self.earth, Vec3::new(0.0, 0.0, -1.0), Vec3::new(40.0, 40.0, 1.0))
    }

    /// Somebody who holds something away from himself.
    fn somebody(&self, at: Vec3) -> Vec<Draw> {
        vec![
            self.stands(self.cloth, at, Vec3::new(0.5, 0.3, 1.8)),
            self.stands(self.cloth, at + Vec3::new(0.7, 0.0, 1.2), Vec3::new(1.0, 0.1, 0.1)),
        ]
    }

    fn look(&mut self, frame: &Frame) -> Vec<[u8; 4]> {
        self.renderer.render(self.target, frame).unwrap();
        self.renderer.read(self.target).unwrap().as_chunks::<4>().0.to_vec()
    }

    fn end(mut self) {
        assert_eq!(self.renderer.messages(), [""; 0]);
    }
}

fn sun() -> [Light; 1] {
    [Light {
        kind: LightKind::Directional,
        place: SUN.into(),
        color: [3.0; 3],
        range: 0.0,
        casts_shadow: true,
    }]
}

fn frame<'a>(draws: &'a [Draw], lights: &'a [Light]) -> Frame<'a> {
    let aspect = SIZE[0] as f32 / SIZE[1] as f32;
    let camera = Camera::look_at(
        Vec3::new(1.0, -7.0, 5.0),
        Vec3::new(0.5, 0.0, 0.0),
        0.8,
        aspect,
        0.1,
        60.0,
    );
    Frame {
        sky: [0.2; 3],
        ground: [0.2; 3],
        lights,
        draws,
        effects: Effects::NONE,
        output: Output { tone_curve: ToneCurve::None, ..Output::default() },
        ..Frame::new(camera)
    }
}

/// One cascade that is finer than anything that it is compared with.
fn cascades() -> Option<Shadows> {
    Some(Shadows { distance: 20.0, cascades: 1, resolution: 4096, split: 0.0, softness: 0.0 })
}

/// The shade of somebody who is made of so many draws, the last of which he holds.
fn shade(place: Vec3, draws: u32, name: u64) -> Shade {
    let draws = [0, draws.saturating_sub(1).max(1), draws.max(1)];
    Shade { slot: 3, name, place, taken: place, strength: [1.0, 0.0], draws }
}

fn shades<'a>(list: &'a [Shade], draws: &'a [Draw], people: [u32; 2]) -> Shades<'a> {
    let outline = [[0.0, 1.0]; 2];
    Shades { list, draws, joints: &[], sheet: None, outline, edge: EDGE, taps: SHARP, people }
}

/// Pixels that are neither as bright as each other nor of somebody, and those that are darker than in the open.
fn apart(a: &[[u8; 4]], b: &[[u8; 4]]) -> (usize, usize) {
    let open = a.iter().map(|pixel| pixel[1]).max().unwrap();
    let ground = || a.iter().zip(b).filter(|(a, b)| a[1] > 0 && b[1] > 0);
    let differ = ground().filter(|(a, b)| a[1].abs_diff(b[1]) > 24).count();
    (differ, ground().filter(|(a, _)| a[1] + 24 < open).count())
}

fn a_picture_of_somebody_lays_his_shadow_where_cascades_have_it(api: Api) {
    let (mut yard, sun) = (Yard::new(api), sun());
    let person = yard.somebody(Vec3::ZERO);
    let draws = [vec![yard.ground()], person.clone()].concat();
    let usual = frame(&draws, &sun);
    let effects = Effects { shadows: cascades(), ..Effects::NONE };
    let wanted = yard.look(&Frame { effects, ..usual });
    let list = [shade(Vec3::ZERO, 2, 7)];
    let shades = Some(shades(&list, &person, [1, 3]));
    let got = yard.look(&Frame { shades, ..usual });
    let (differ, dark) = apart(&wanted, &got);
    println!("{differ} of {dark} pixels in the shadow differ");
    assert!(dark > 800 && differ * 20 < dark, "{differ} of {dark}");
    yard.end();
}

fn a_picture_stays_and_goes_with_him_until_it_has_another_name(api: Api) {
    let (mut yard, sun) = (Yard::new(api), sun());
    let there = Vec3::new(1.2, 0.6, 0.0);
    let [first, moved] = [Vec3::ZERO, there].map(|at| yard.somebody(at));
    let ground = [yard.ground()];
    let usual = frame(&ground, &sun);
    let mut look = |draws: &[Draw], shade: Shade| {
        let list = [shade];
        yard.look(&Frame { shades: Some(shades(&list, draws, [0; 2])), ..usual })
    };
    let began = look(&first, shade(Vec3::ZERO, 2, 1));
    // Somebody else is in the draws now, and nobody asks for him.
    let other = [Draw { color: [0.0; 4], ..first[1] }];
    let gone = Shade { place: there, ..shade(Vec3::ZERO, 1, 1) };
    let went = look(&other, gone);
    let anew = look(&moved, shade(there, 2, 2));
    assert!(apart(&began, &went).0 > 1000, "the shadow has moved");
    let (differ, dark) = apart(&went, &anew);
    assert!(differ * 50 < dark, "{differ} of {dark}");
    yard.end();
}

fn a_map_of_the_scene_has_the_shadows_that_cascades_have(api: Api) {
    let (mut yard, sun) = (Yard::new(api), sun());
    let house = yard.stands(yard.earth, Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.5, 0.8, 1.4));
    let draws = [yard.ground(), house];
    let usual = frame(&draws, &sun);
    let effects = Effects { shadows: cascades(), ..Effects::NONE };
    let wanted = yard.look(&Frame { effects, ..usual });
    let desc = SunMapDesc {
        towards: SUN.into(),
        low: [-20.0, -20.0, -1.0],
        high: [20.0, 20.0, 2.0],
        resolution: 4096,
        softness: 0.0,
    };
    let map = yard.renderer.create_sun_map(&desc, &draws).unwrap();
    let sun_map = Some(map);
    let got = yard.look(&Frame { sun_map, ..usual });
    let (differ, dark) = apart(&wanted, &got);
    println!("{differ} of {dark} pixels in the shadow differ");
    assert!(dark > 2000 && differ * 20 < dark, "{differ} of {dark}");
    // It stays as it is, whatever is in a frame.
    let alone = [yard.ground()];
    let later = yard.look(&Frame { sun_map, ..frame(&alone, &sun) });
    assert!(apart(&wanted, &later).1 > 2000);
    let wrong = SunMapDesc { high: desc.low, ..desc };
    assert!(yard.renderer.create_sun_map(&wrong, &draws).is_err());
    yard.renderer.destroy_sun_map(map).unwrap();
    assert!(yard.renderer.render(yard.target, &Frame { sun_map, ..usual }).is_err());
    yard.end();
}

fn texture(yard: &mut Yard, color: u8, alpha: u8) -> TextureId {
    let (size, format) = ([1, 1], PixelFormat::Rgba8);
    let source = TextureSource::Pixels { size, format, levels: &[&[color, color, color, alpha]] };
    yard.renderer.create_texture(source, TextureUse::Data).unwrap()
}

fn a_sheet_is_as_dark_as_its_texture_says(api: Api) {
    let (mut yard, sun) = (Yard::new(api), sun());
    let ground = [yard.ground()];
    // No sky, so that all of the light can go.
    let usual = Frame { sky: [0.0; 3], ground: [0.0; 3], ..frame(&ground, &sun) };
    let open = yard.look(&usual);
    // The middle of the picture lies on the ground behind somebody who is a metre away towards the sun.
    let middle = SUN.normalize() + Vec3::new(0.5, 0.0, -0.4);
    let person = [yard.stands(yard.cloth, middle, Vec3::splat(0.8))];
    let at = (SIZE[1] / 2 * SIZE[0] + SIZE[0] / 2) as usize;
    let light = |pixel: [u8; 4]| (f32::from(pixel[1]) / 255.0 + 0.055).powf(2.4);
    for (color, alpha, covered) in [(255, 255, 1.0), (0, 255, 0.8), (0, 0, 0.0)] {
        let sheet = Some(texture(&mut yard, color, alpha));
        let list = [Shade { strength: [0.0, 0.5], ..shade(middle, 1, 1) }];
        let shades = Shades { sheet, ..shades(&list, &person, [0; 2]) };
        let seen = yard.look(&Frame { shades: Some(shades), ..usual });
        let left = light(seen[at]) / light(open[at]);
        let wanted = 1.0 - 0.5 * covered;
        assert!((left - wanted).abs() < 0.02, "{left} is left, and not {wanted}");
    }
    yard.end();
}

fn no_shade_falls_on_people(api: Api) {
    let (mut yard, sun) = (Yard::new(api), sun());
    // Where the shadow of his body lies.
    let other = yard.stands(yard.earth, Vec3::new(0.5, -0.35, 0.0), Vec3::new(0.5, 0.5, 0.3));
    let person = yard.somebody(Vec3::ZERO);
    let draws = [yard.ground(), other];
    let usual = frame(&draws, &sun);
    let list = [shade(Vec3::ZERO, 2, 1)];
    let mut look =
        |people| yard.look(&Frame { shades: Some(shades(&list, &person, people)), ..usual });
    let (thing, somebody) = (look([0; 2]), look([1, 2]));
    let lighter = thing.iter().zip(&somebody).filter(|(a, b)| a[1] + 24 < b[1]).count();
    assert!(lighter > 200, "{lighter} pixels");
    yard.end();
}
