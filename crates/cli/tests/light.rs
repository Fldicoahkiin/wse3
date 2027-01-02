//! Light, shadows and movement against sources that do not share the renderer's code.

#[path = "support/python.rs"]
mod python;
#[path = "support/soldier.rs"]
mod soldier;
mod support;

use glam::Vec3;
use openwarband::{
    picture::Picture,
    scene::{Effects, LightSource, Person, Scene, Shadows, ToneCurve, View},
    stage::Stage,
};
use openwarband_render::{
    Affine, Api, Camera, DeviceOptions, Draw, Frame, Indices, JointRange, Layer, Light, LightKind,
    Material, MeshData, Renderer, TargetDesc, TargetFormat, Vertex, from_highlight,
};
use serde_json::{Value, json};

const TOWARDS: [f32; 3] = [-0.45, 0.75, 0.8];

fn renderer(api: Api) -> Renderer {
    let options = DeviceOptions { api, validation: true, ..Default::default() };
    let renderer = Renderer::new(&options).unwrap();
    assert!(renderer.adapter().validation, "{api:?} validation is not on, see README.md");
    renderer
}

/// Cameras along a walk through a scene, looking around: what a player sees in a few frames.
fn walk() -> Vec<Camera> {
    (0..24)
        .map(|i| {
            let i = i as f32;
            let eye = Vec3::new(120.0 + i * 0.013, 85.0 + i * 0.041, 1.7 + (i * 0.7).sin() * 0.02);
            let turn = i * 0.05;
            let target = eye + Vec3::new(turn.sin(), turn.cos(), -0.1);
            Camera::look_at(eye, target, 1.0, 16.0 / 9.0, 0.1, 400.0)
        })
        .collect()
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and Python with numpy"]
fn cascades_hold_what_the_camera_sees_and_do_not_crawl() {
    let mut renderer = renderer(Api::Direct3d11);
    let desc = TargetDesc { size: [320, 180], format: TargetFormat::Rgba8, shared: false };
    let target = renderer.create_target(&desc).unwrap();
    let lights = [Light {
        kind: LightKind::Directional,
        place: TOWARDS,
        color: [1.0; 3],
        range: 0.0,
        casts_shadow: true,
    }];
    let settings = openwarband_render::Shadows::default();
    let views: Vec<Value> = walk()
        .into_iter()
        .map(|camera| {
            let frame = Frame { lights: &lights, ..Frame::new(camera) };
            let report = renderer.render(target, &frame).unwrap();
            let cascade = |c: &openwarband_render::Cascade| {
                json!({
                    "start": c.start,
                    "end": c.end,
                    "texel": c.texel,
                    "view_projection": c.view_projection.as_flattened(),
                })
            };
            let edges = [camera.left_edge, camera.right_edge, camera.bottom_edge, camera.top_edge];
            json!({
                "position": camera.position,
                "right": camera.right,
                "up": camera.up,
                "forward": camera.forward,
                "edges": edges,
                "near": camera.near,
                "cascades": report.cascades.iter().map(cascade).collect::<Vec<_>>(),
            })
        })
        .collect();
    let answer = python::reference(
        "cascades",
        &json!({
            "distance": settings.distance,
            "split": settings.split,
            "resolution": settings.resolution,
            "towards": TOWARDS,
            "points": [[120.0, 86.0, 0.0], [121.5, 90.0, 1.8], [100.0, 120.0, 3.0]],
            "views": views,
        }),
    );
    assert_eq!(renderer.messages(), [""; 0]);
    println!("{answer}");
    let number = |name: &str| answer[name].as_f64().unwrap();
    assert!(number("ends") < 1e-5, "ranges follow the published split");
    assert!(number("texel") < 1e-5 && number("turned") < 1e-6);
    // The filter reaches seven texels past a point, and snapping moves the map by one more.
    assert!(number("outside") < -6.9, "corners stay inside the maps with room for the filter");
    assert!(number("crawl") < 0.02, "points keep their place between the texels");
    assert!(number("moved") > 1.0, "every map follows the camera");
}

/// A soldier on the ground in nothing but sunlight.
fn sunlit() -> Scene {
    Scene {
        size: [960, 960],
        camera: View {
            eye: [2.2, 4.4, 2.6],
            target: [0.3, -0.4, 0.6],
            fov: 36.0,
            ..Default::default()
        },
        lights: vec![LightSource::Directional {
            towards: TOWARDS,
            color: [3.0; 3],
            casts_shadow: true,
        }],
        sky: [0.0; 3],
        ground: [0.0; 3],
        tone_curve: ToneCurve::None,
        // The hardest edge there is. A softer one takes thin shadows such as the sword's below half.
        effects: Effects {
            shadows: Some(Shadows { softness: 0.0, ..Default::default() }),
            ..Effects::NONE
        },
        floor: 40.0,
        people: vec![Person { progress: Some(0.25), ..soldier::soldier("stand_single") }],
        ..Default::default()
    }
}

fn check_shadow(api: Api, name: &str) {
    let scene = sunlit();
    let library = support::library();
    let mut renderer = renderer(api);
    let mut stage = Stage::new(&mut renderer, &library, &scene).unwrap();
    let desc = TargetDesc { size: scene.size, format: TargetFormat::Rgba8, shared: false };
    let target = renderer.create_target(&desc).unwrap();
    stage.render(&mut renderer, target, 0, 0.0, None).unwrap();
    let picture = Picture::new(scene.size, &renderer.read(target).unwrap()).unwrap();
    let path = soldier::folder("shadow").join(name);
    picture.save(&path).unwrap();
    assert_eq!(renderer.messages(), [""; 0]);
    let answer = python::reference(
        "shadow",
        &json!({
            "size": scene.size,
            "camera": scene.camera,
            "action": "stand_single",
            "variant": 0,
            "progress": 0.25,
            "towards": TOWARDS,
            "pictures": [path],
            "parts": soldier::parts(),
        }),
    );
    println!("{answer}");
    let shadow = answer["shadow"].as_f64().unwrap();
    let picture = &answer["pictures"][0];
    assert!(shadow > 15_000.0);
    assert!(picture["different"].as_f64().unwrap() / shadow < 0.03);
    // The filter reaches one and a half texels, and each of its samples blends over one more. On
    // this ground a texel covers up to 1.7 pixels.
    assert!(picture["farthest"].as_u64().unwrap() <= 4);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and Python with numpy and Pillow"]
fn the_shadow_on_the_ground_is_the_projected_figure_on_vulkan() {
    check_shadow(Api::Vulkan, "vulkan.png");
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and Python with numpy and Pillow"]
fn the_shadow_on_the_ground_is_the_projected_figure_on_direct3d() {
    check_shadow(Api::Direct3d11, "d3d11.png");
}

/// A soldier runs while the camera moves past.
#[test]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and Python with numpy"]
fn motion_is_that_of_the_figure_between_two_moments() {
    let camera =
        |x: f32| View { eye: [x, 4.2, 1.4], target: [0.0, 0.0, 0.9], ..Default::default() };
    let scene = |x: f32| Scene {
        size: [640, 800],
        camera: camera(x),
        floor: 0.0,
        effects: Effects { temporal_antialiasing: true, ..Effects::NONE },
        people: vec![soldier::soldier("run_forward_onehanded")],
        ..Default::default()
    };
    let (first, second) = (scene(0.9), scene(1.0));
    let library = support::library();
    let mut renderer = renderer(Api::Vulkan);
    let desc = TargetDesc { size: first.size, format: TargetFormat::Rgba8, shared: false };
    let target = renderer.create_target(&desc).unwrap();
    // The action takes 0.8 seconds.
    let times = [0.20f32, 0.24];
    let mut stage = Stage::new(&mut renderer, &library, &first).unwrap();
    stage.render(&mut renderer, target, 0, times[0], None).unwrap();
    let mut stage = Stage::new(&mut renderer, &library, &second).unwrap();
    stage.render(&mut renderer, target, 1, times[1], Some(times[0])).unwrap();
    let path = soldier::folder("motion").join("motion.bin");
    std::fs::write(&path, renderer.read_layer(target, Layer::Motion).unwrap()).unwrap();
    let moment = |scene: &Scene, time: f32| {
        json!({
            "eye": scene.camera.eye,
            "target": scene.camera.target,
            "fov": scene.camera.fov,
            "near": scene.camera.near,
            "action": "run_forward_onehanded",
            "variant": 0,
            "progress": f64::from(time) / 0.8,
        })
    };
    let answer = python::reference(
        "motion",
        &json!({
            "size": second.size,
            "now": moment(&second, times[1]),
            "before": moment(&first, times[0]),
            "parts": soldier::parts(),
            // The second frame is a quarter pixel left and a sixth down.
            "shift": [-0.25, 1.0 / 6.0],
            "image": path,
        }),
    );
    println!("{answer}");
    let number = |name: &str| answer[name].as_f64().unwrap();
    assert!(number("covered") > 50_000.0 && number("largest_movement") > 10.0);
    assert!(number("mean_error") < 0.02 && number("share_over_a_tenth") < 0.001);
    assert_eq!(renderer.messages(), [""; 0]);
}

/// Highlights of the game's own materials, as they go to the graphics card.
#[test]
#[ignore = "needs OPENWARBAND_GAME and Python with numpy"]
fn converted_materials_send_back_as_much_light_as_the_originals() {
    let library = support::library();
    let request: Vec<Value> = library
        .materials()
        .filter(|m| m.specular.is_some() && m.specular_color.iter().any(|&c| c > 0.0))
        .map(|m| {
            let (reflectance, roughness) = from_highlight(m.gloss, m.specular_color);
            json!({
                "exponent": m.gloss,
                "color": m.specular_color,
                "reflectance": reflectance,
                "roughness": roughness,
            })
        })
        .collect();
    let answer = python::reference("materials", &json!(request));
    println!("{answer}");
    assert!(answer["count"].as_u64().unwrap() > 100);
    assert!(answer["energy"].as_f64().unwrap() < 0.03);
    assert!(answer["peak"].as_f64().unwrap() < 1e-5);
}

/// Radiance of a square of each material under one light, seen from in front.
fn lit(api: Api, surfaces: &[(Material, [f32; 3])]) -> Vec<f32> {
    let mut renderer = renderer(api);
    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let vertices = corners.map(|[x, z]| Vertex {
        position: [x, 0.0, z],
        normal: [0.0, -1.0, 0.0],
        tangent: [0.0; 4],
        uv: [0.0; 2],
        color: [255; 4],
        joints: [0; 4],
        weights: [0.0; 4],
    });
    let indices = Indices::U16(&[0, 1, 2, 0, 2, 3]);
    let mesh = MeshData { vertices: &vertices, indices, dynamic: false };
    let mesh = renderer.create_mesh(&mesh).unwrap();
    let desc = TargetDesc { size: [15, 15], format: TargetFormat::Rgba16Float, shared: false };
    let target = renderer.create_target(&desc).unwrap();
    let radiance = surfaces
        .iter()
        .map(|(material, towards)| {
            let draws = [Draw {
                mesh,
                material: renderer.create_material(material).unwrap(),
                transform: Affine::IDENTITY,
                color: [1.0; 4],
                joints: JointRange::default(),
                uv_offset: [0.0; 2],
            }];
            let lights = [Light {
                kind: LightKind::Directional,
                place: *towards,
                color: [std::f32::consts::PI; 3],
                range: 0.0,
                casts_shadow: false,
            }];
            let eye = Vec3::from(EYE);
            let camera = Camera::look_at(eye, Vec3::ZERO, 0.01, 1.0, 0.1, 100.0);
            let effects =
                openwarband_render::Effects { specular: true, ..openwarband_render::Effects::NONE };
            let frame = Frame { lights: &lights, draws: &draws, effects, ..Frame::new(camera) };
            renderer.render(target, &frame).unwrap();
            let pixels = renderer.read(target).unwrap();
            // Red in the middle.
            let at = (7 * 15 + 7) * 8;
            let bits = u16::from_le_bytes([pixels[at], pixels[at + 1]]);
            f32::from(1024 + (bits & 1023)) * 2f32.powi(i32::from(bits >> 10 & 31) - 25)
        })
        .collect();
    assert_eq!(renderer.messages(), [""; 0]);
    radiance
}

const EYE: [f32; 3] = [3.0, -9.0, 2.0];

fn surfaces() -> Vec<(Material, [f32; 3])> {
    let lights = [[0.3, -1.0, 0.4], [-1.0, -0.9, -0.1], [-0.3, -1.0, -0.25], [0.1, -0.2, 1.0]];
    let looks = [(0.04, 0.3, 0.5), (0.6, 0.55, 0.1), (0.25, 0.9, 0.3)];
    let look = |(reflectance, roughness, albedo): (f32, f32, f32)| Material {
        color: [albedo; 4],
        reflectance: [reflectance; 3],
        roughness,
        ..Default::default()
    };
    looks.iter().flat_map(|&l| lights.map(|light| (look(l), light))).collect()
}

fn highlights_differ(api: Api) -> f64 {
    let surfaces = surfaces();
    let request: Vec<_> = surfaces
        .iter()
        .map(|(material, light)| {
            json!({
                "normal": [0.0, -1.0, 0.0],
                "eye": EYE,
                "light": light,
                "reflectance": f64::from(material.reflectance[0]),
                "roughness": f64::from(material.roughness),
                "albedo": f64::from(material.color[0]),
            })
        })
        .collect();
    let expected: Vec<f64> =
        serde_json::from_value(python::reference("highlight", &json!(request))).unwrap();
    let seen = lit(api, &surfaces);
    println!("{expected:.4?}\n{seen:.4?}");
    let differences = seen.iter().zip(&expected).map(|(a, b)| (f64::from(*a) / b - 1.0).abs());
    differences.fold(0.0, f64::max)
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and Python with numpy"]
fn highlights_follow_the_published_model_on_vulkan() {
    assert!(highlights_differ(Api::Vulkan) < 0.005);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and Python with numpy"]
fn highlights_follow_the_published_model_on_direct3d() {
    assert!(highlights_differ(Api::Direct3d11) < 0.005);
}
