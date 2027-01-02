//! A program in C draws a soldier through `openwarband.h`, and gets the picture that Rust gets.
#![cfg(windows)]

use openwarband::{
    resources::{self, Pace, TextureEntry},
    scene::{AmbientOcclusion, Effects, Person, Scene},
    stage::Content,
};
use openwarband_assets::Library;
use openwarband_c::{
    OPENWARBAND_ALPHA_MASK, OPENWARBAND_ALPHA_OPAQUE, OPENWARBAND_LIGHT_DIRECTIONAL,
    OPENWARBAND_USE_COLOR, OPENWARBAND_USE_DATA, openwarband_cover, openwarband_cover_surface,
    openwarband_light, openwarband_material_data,
};
use openwarband_render::{
    Alpha, Api, DeviceOptions, Draw, Frame, Material, MaterialId, MeshId, Previous, Renderer,
    TargetDesc, TargetFormat, TextureId, TextureUse,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
    time::Duration,
};

/// As in `frame.c`.
const FRAMES: u32 = 3;

fn soldier() -> Scene {
    let items = [
        "itm_mail_hauberk",
        "itm_mail_chausses",
        "itm_leather_gloves",
        "itm_nordic_huscarl_helmet",
        "itm_sword_viking_3",
        "itm_plate_covered_round_shield",
    ];
    Scene {
        size: [480, 640],
        // As a new frame has them.
        background: [0.0, 0.0, 0.0, 1.0],
        effects: Effects {
            ambient_occlusion: Some(AmbientOcclusion::default()),
            ..Effects::default()
        },
        people: vec![Person {
            items: items.map(String::from).into(),
            action: "stand_single".into(),
            progress: Some(0.25),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn library() -> Library {
    let game =
        std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME names the game folder");
    Library::open(game.as_ref(), "Native").unwrap()
}

/// The scene without the rules that game materials have for light, which the C interface does not know.
fn content<'a>(library: &'a Library, scene: &Scene) -> Content<'a> {
    let mut content = Content::new(library, scene).unwrap();
    for (_, material) in &mut content.catalog.materials {
        material.technique = None;
    }
    content
}

/// Picture of the last frame through the Rust interface.
fn expected(api: Api) -> Vec<u8> {
    let (library, scene) = (library(), soldier());
    let mut content = content(&library, &scene);
    let mut renderer =
        Renderer::new(&DeviceOptions { api, steady: true, ..Default::default() }).unwrap();
    let pace = Pace { per_frame: Duration::MAX };
    let nothing = HashSet::new();
    let loaded =
        resources::load(&mut renderer, &mut content.catalog, &nothing, pace, |_, _| Ok(()))
            .unwrap();
    let mut moment = content.moment(0.0, None, None);
    for draw in &mut moment.draws {
        draw.mesh = loaded.meshes[draw.mesh.0 as usize];
        draw.material = loaded.materials[draw.material.0 as usize];
    }
    let desc = TargetDesc { size: scene.size, format: TargetFormat::Bgra8, shared: false };
    let target = renderer.create_target(&desc).unwrap();
    let transforms: Vec<_> = moment.draws.iter().map(|draw| draw.transform).collect();
    let previous = Previous { transforms: &transforms, joints: &moment.joints };
    for index in 0..FRAMES {
        let frame = Frame {
            lights: &scene.lights(),
            sky: scene.sky,
            ground: scene.ground,
            background: scene.background,
            index,
            effects: scene.effects(),
            output: scene.output(),
            joints: &moment.joints,
            draws: &moment.draws,
            order: scene.order(),
            previous: (index > 0).then_some(previous),
            ..Frame::new(scene.camera())
        };
        renderer.render(target, &frame).unwrap();
    }
    renderer.read(target).unwrap()
}

fn raw<T: Copy>(items: &[T]) -> &[u8] {
    // SAFETY: only used for structures without padding.
    unsafe { std::slice::from_raw_parts(items.as_ptr().cast(), size_of_val(items)) }
}

fn material(material: &Material) -> openwarband_material_data {
    let texture = |id: Option<TextureId>| id.map_or(0, |id| id.0 + 1);
    let (alpha, cutoff) = match material.alpha {
        Alpha::Mask(cutoff) => (OPENWARBAND_ALPHA_MASK, cutoff),
        _ => (OPENWARBAND_ALPHA_OPAQUE, 0.0),
    };
    openwarband_material_data {
        struct_size: size_of::<openwarband_material_data>() as u32,
        base_color: texture(material.base_color),
        normal: texture(material.normal),
        specular: texture(material.specular),
        color: material.color,
        reflectance: material.reflectance,
        reflectance_limit: material.reflectance_limit,
        roughness: material.roughness,
        alpha,
        cutoff,
        unlit: material.unlit.into(),
        two_sided: material.two_sided.into(),
        writes_depth: material.writes_depth.into(),
        casts_shadow: material.casts_shadow.into(),
        cover: NO_COVER,
        ignores_shadows: 0,
        metal: [0.0; 3],
        metal_share: 0.0,
    }
}

const NO_COVER: openwarband_cover = openwarband_cover {
    mask: 0,
    mask_scale: [0.0; 2],
    mask_offset: [0.0; 2],
    surfaces: [openwarband_cover_surface { base_color: 0, normal: 0, color: [0.0; 3], repeat: 0.0 };
        3],
};

/// The scene in the order that `read_scene` of `frame.c` reads it.
fn write_scene(scene: &Scene, path: &Path) {
    let library = library();
    let content = content(&library, scene);
    let moment = content.moment(0.0, None, None);
    let catalog = content.catalog;
    let mut out = vec![];
    let mut put = |bytes: &[u8]| out.extend_from_slice(bytes);
    let count = |n: usize| (n as u32).to_le_bytes();
    put(raw(&scene.size));
    put(raw(&[scene.camera()]));
    put(raw(&[scene.sky, scene.ground]));
    let light = |light: &openwarband_render::Light| openwarband_light {
        kind: OPENWARBAND_LIGHT_DIRECTIONAL,
        place: light.place,
        color: light.color,
        range: light.range,
        casts_shadow: light.casts_shadow.into(),
    };
    let lights: Vec<_> = scene.lights().iter().map(light).collect();
    put(&count(lights.len()));
    put(raw(&lights));
    put(&count(catalog.textures.len()));
    for (texture, usage) in &catalog.textures {
        let TextureEntry::File(path) = texture else { panic!("a texture that is no file") };
        let bytes = std::fs::read(path).unwrap();
        let usage =
            if *usage == TextureUse::Color { OPENWARBAND_USE_COLOR } else { OPENWARBAND_USE_DATA };
        put(&usage.to_le_bytes());
        put(&count(bytes.len()));
        put(&bytes);
    }
    put(&count(catalog.materials.len()));
    put(raw(&catalog.materials.iter().map(|(_, m)| material(m)).collect::<Vec<_>>()));
    put(&count(catalog.meshes.len()));
    for mesh in catalog.meshes {
        let mesh = mesh.source.content().unwrap();
        put(&count(mesh.vertices.len()));
        put(raw(&mesh.vertices));
        put(&count(mesh.indices.len()));
        put(raw(&mesh.indices));
    }
    put(&count(moment.joints.len()));
    put(raw(&moment.joints));
    put(&count(moment.draws.len()));
    let numbered = |draw: &Draw| Draw {
        mesh: MeshId(draw.mesh.0 + 1),
        material: MaterialId(draw.material.0 + 1),
        ..*draw
    };
    put(raw(&moment.draws.iter().map(numbered).collect::<Vec<_>>()));
    std::fs::write(path, out).unwrap();
}

/// Folder with the compiled program and its scene.
fn folder() -> &'static Path {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("frame");
        std::fs::create_dir_all(&folder).unwrap();
        // The program loads the library that was built along with this test.
        let machine = if cfg!(target_pointer_width = "32") { "i686" } else { "x86_64" };
        let mut compiler = cc::Build::new()
            .target(&format!("{machine}-pc-windows-msvc"))
            .host("x86_64-pc-windows-msvc")
            .opt_level(0)
            .cargo_metadata(false)
            .warnings_into_errors(true)
            .extra_warnings(true)
            .flag("/std:c11")
            .include(here.join("include"))
            .get_compiler()
            .to_command();
        let output = compiler
            .current_dir(&folder)
            .arg(here.join("examples/frame.c"))
            .args(["/Fe:frame.exe", "/link", "d3d11.lib", "dxgi.lib", "dxguid.lib"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
        write_scene(&soldier(), &folder.join("scene.bin"));
        folder
    })
}

/// Picture that the C program gets.
fn drawn(api: &str, mode: &str) -> Vec<u8> {
    let folder = folder();
    let library = std::env::current_exe().unwrap().with_file_name("openwarband_c.dll");
    let picture = folder.join(format!("{api}-{mode}.bin"));
    let output = Command::new(folder.join("frame.exe"))
        .arg(library)
        .args([api, mode])
        .arg(folder.join("scene.bin"))
        .arg(&picture)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    println!("{text}");
    // The end of the program too: Vulkan reports what is still alive when the device goes.
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && errors.is_empty(), "{errors}");
    assert!(text.contains(&format!("OpenWarband {}", openwarband_version::VERSION)), "{text}");
    // Without it, having no messages would mean nothing. There is no Vulkan layer for 32 bits.
    let checked = cfg!(target_pointer_width = "64") || api != "vulkan";
    assert!(!checked || text.contains("validation 1"), "validation is not on, see README.md");
    std::fs::read(picture).unwrap()
}

fn assert_same(drawn: &[u8], expected: &[u8]) {
    let covered = expected.as_chunks::<4>().0.iter().filter(|p| p[..3] != [0; 3]).count();
    let different = drawn.iter().zip(expected).filter(|(a, b)| a != b).count();
    println!("{covered} pixels covered, {different} bytes different");
    assert_eq!(drawn.len(), expected.len());
    assert!(covered * 4 > expected.len() / 4);
    assert_eq!(different, 0);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and Visual C++"]
fn vulkan_from_c_is_vulkan_from_rust() {
    assert_same(&drawn("vulkan", "own"), &expected(Api::Vulkan));
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and Visual C++"]
fn direct3d_from_c_is_direct3d_from_rust() {
    assert_same(&drawn("d3d11", "own"), &expected(Api::Direct3d11));
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and Visual C++"]
fn a_host_receives_the_picture_in_its_own_texture() {
    assert_same(&drawn("d3d11", "open"), &expected(Api::Direct3d11));
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and Visual C++"]
fn a_host_can_open_the_renderers_target() {
    assert_same(&drawn("d3d11", "share"), &expected(Api::Direct3d11));
}
