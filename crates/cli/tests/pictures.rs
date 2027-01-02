//! The two backends against each other, and both against an outline worked out in Python.

#[path = "support/python.rs"]
mod python;
#[path = "support/soldier.rs"]
mod soldier;
mod support;

use openwarband::{
    picture::Picture,
    scene::{Effects, Person, Prop, Scene, SkyMap, ToneCurve, View},
    stage::Stage,
};
use openwarband_render::{Adapter, Api, DeviceOptions, Renderer, TargetDesc, TargetFormat};
use serde_json::json;

const BACKGROUND: [u8; 4] = [255, 0, 255, 255];
/// Enough for temporal antialiasing to take each of its shifts, where it is on.
const FRAMES: u32 = 8;

fn soldier() -> Scene {
    Scene {
        // Pure magenta stays the same through the output pass without a tone curve.
        background: [1.0, 0.0, 1.0, 1.0],
        tone_curve: ToneCurve::None,
        floor: 0.0,
        effects: Effects { normal_maps: true, ..Effects::NONE },
        people: vec![Person { progress: Some(0.25), ..soldier::soldier("stand_single") }],
        ..Default::default()
    }
}

/// Five people in three skins' worth of clothes and four actions: 100 joints in one buffer.
fn group() -> Scene {
    let person = |items: &[&str], action: &str, progress, x, heading| Person {
        items: items.iter().map(|i| i.to_string()).collect(),
        action: action.into(),
        progress: Some(progress),
        position: [x, 0.0, 0.0],
        heading,
        ..Default::default()
    };
    let soldier = soldier();
    let guard: Vec<_> = soldier.people[0].items.iter().map(String::as_str).collect();
    let mut archer = person(&["itm_hunting_bow"], "stand_man", 0.1, 0.4, 0.0);
    archer.skin = "woman".into();
    Scene {
        size: [1600, 900],
        camera: View {
            eye: [0.4, 6.4, 1.7],
            target: [0.0, 0.0, 0.9],
            fov: 30.0,
            ..Default::default()
        },
        people: vec![
            person(&guard, "stand_single", 0.25, -2.0, 90.0),
            person(&guard, "stand_single", 0.25, -0.8, 180.0),
            archer,
            person(
                &["itm_haubergeon", "itm_leather_boots", "itm_sword_medieval_a"],
                "run_forward_onehanded",
                0.3,
                1.5,
                -40.0,
            ),
            person(
                &["itm_lamellar_vest", "itm_leather_boots", "itm_vaegir_lamellar_helmet"],
                "walk_forward",
                0.6,
                2.6,
                40.0,
            ),
        ],
        ..soldier
    }
}

fn draw(scene: &Scene, api: Api, anisotropy: u8) -> (Picture, Adapter) {
    let library = support::library();
    let options =
        DeviceOptions { api, validation: true, anisotropy, steady: true, ..Default::default() };
    let mut renderer = Renderer::new(&options).unwrap();
    // Without it, having no messages would mean nothing.
    assert!(renderer.adapter().validation, "{api:?} validation is not on, see README.md");
    let mut stage = Stage::new(&mut renderer, &library, scene).unwrap();
    let desc = TargetDesc { size: scene.size, format: TargetFormat::Rgba8, shared: false };
    let target = renderer.create_target(&desc).unwrap();
    for index in 0..FRAMES {
        let before = index.checked_sub(1).map(|_| 0.0);
        stage.render(&mut renderer, target, index, 0.0, before).unwrap();
    }
    let picture = Picture::new(scene.size, &renderer.read(target).unwrap()).unwrap();
    assert_eq!(renderer.messages(), [""; 0]);
    (picture, renderer.adapter().clone())
}

/// Draws with both backends, on the same card.
fn draw_both(scene: &Scene, anisotropy: u8) -> [Picture; 2] {
    let (vulkan, first) = draw(scene, Api::Vulkan, anisotropy);
    let (d3d11, second) = draw(scene, Api::Direct3d11, anisotropy);
    assert!(first.luid.is_some());
    assert_eq!(first.luid, second.luid, "{} and {}", first.name, second.name);
    [vulkan, d3d11]
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn backends_agree_to_the_last_bit_without_anisotropic_filtering() {
    let [vulkan, d3d11] = draw_both(&group(), 1);
    let (difference, _) = vulkan.compare(&d3d11, BACKGROUND).unwrap();
    println!("{difference:?}");
    assert!(difference.covered > 0.1);
    assert_eq!(difference.largest, 0);
}

/// Drivers choose the samples of anisotropic filtering, and choose differently for each API.
#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn backends_look_the_same_with_anisotropic_filtering() {
    let [vulkan, d3d11] = draw_both(&group(), 16);
    let (difference, _) = vulkan.compare(&d3d11, BACKGROUND).unwrap();
    println!("{difference:?}");
    assert!(difference.covered > 0.1);
    assert!(difference.mean < 0.25 && difference.outliers < 0.003);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn backends_look_the_same_with_every_effect() {
    let prop = |mesh: &str, position| Prop { mesh: mesh.into(), position, heading: 180.0 };
    let scene = Scene {
        effects: Effects::default(),
        floor: 400.0,
        fog_color: [0.45, 0.55, 0.7],
        fog_density: 0.004,
        sky_map: Some(SkyMap { mesh: "skybox_cloud_1".into(), ..Default::default() }),
        props: vec![
            prop("banner_a01", [-1.4, -0.8, 2.15]),
            prop("prt_mesh_fire_2", [0.9, 0.8, 0.35]),
            prop("pic_mb_warrior_1", [0.4, 0.9, 0.01]),
        ],
        ..group()
    };
    let [vulkan, d3d11] = draw_both(&scene, 16);
    let (difference, _) = vulkan.compare(&d3d11, BACKGROUND).unwrap();
    println!("{difference:?}");
    assert!(difference.covered > 0.9);
    assert!(difference.mean < 0.1 && difference.outliers < 0.001);
}

/// Archive reading, posing, skinning on the graphics card, projection and culling all have to be
/// right for the outlines to agree.
#[test]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and Python with numpy and Pillow"]
fn the_soldier_has_the_outline_of_the_reference() {
    let scene = soldier();
    let folder = soldier::folder("outline");
    let paths = ["vulkan.png", "d3d11.png"].map(|name| folder.join(name));
    for (picture, path) in draw_both(&scene, 16).iter().zip(&paths) {
        picture.save(path).unwrap();
    }
    let answer = python::reference(
        "outline",
        &json!({
            "size": scene.size,
            "camera": scene.camera,
            "action": "stand_single",
            "variant": 0,
            "progress": 0.25,
            "background": BACKGROUND[..3],
            "pictures": paths,
            "parts": soldier::parts(),
        }),
    );
    println!("{answer}");
    let covered = answer["covered"].as_u64().unwrap();
    assert!(covered > 100_000);
    for picture in answer["pictures"].as_array().unwrap() {
        let different = picture["different"].as_u64().unwrap();
        assert!(different * 2000 < covered, "{different} of {covered} pixels");
    }
}
