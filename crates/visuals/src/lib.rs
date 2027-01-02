//! Folders with steps that change the picture: what somebody packs up and gives to others.
//!
//! `visuals.lua` lists the images that the steps share and what happens in which order, and each effect is a file
//! of WGSL with its values at the top. An author writes functions. What binds them to the graphics card is made
//! here, from the images that a function names, so nothing has to be listed twice.
//!
//! A folder is read and checked in full before a graphics card sees any of it, by the rules that
//! [surfaces](openwarband_surface) follow: names of the engine cannot be reached, every loop comes to an end, and a
//! mistake is named with the author's own file and line.

mod file;
mod preset;
mod source;

pub use file::{Effect, Image, ImageFormat, Pack, Place, Step, VIEWS, When};
pub use openwarband_surface::Parameter;
pub use openwarband_table::Problem;
use openwarband_table::{Origin, Parameter as EngineParameter, say};
pub use preset::Preset;
pub use source::{Binding, ENGINES, LOOPS, Shape, Source};

/// Lamps that can have maps for their shadows.
pub const MOST_LAMPS: usize = 8;
/// What decides on the picture itself. Whatever goes beyond the original is off at first.
pub static PARAMETERS: [EngineParameter; 23] = [
    EngineParameter::number("lamps.fires", 0.0, [0.0, 4.0], Origin::Engine, || {
        say!(
            "How bright fires are that the scene has no lamp for. With 0 they light nothing, as in the original. With 1 they are as bright as their flames are large.",
            "场景里没有配灯的火有多亮。0 是不照亮周围，和原版一样；1 是火焰有多大就有多亮。"
        )
    })
    .varying(),
    EngineParameter::number("lamps.hidden", 1.0, [0.0, 4.0], Origin::Engine, || {
        say!(
            "How bright lamps are that stand where nothing burns. Scenes have them to brighten a room, and they cast no shadows.",
            "放在没有火的地方的灯有多亮。场景用它们把屋子照亮，它们不投影。"
        )
    })
    .varying(),
    EngineParameter::number("lamps.brightest", 0.0, [0.0, 100.0], Origin::Engine, || {
        say!(
            "The most light that one lamp gives to a surface, where 1 is white. It keeps wood and iron beside a fire from turning white. From half of it on, light comes near it ever more slowly. 0 is no limit.",
            "一盏灯最多把表面照多亮，1 是白。它让火边的木头和铁不会照成一片白。超过一半以后，越亮就压得越多。0 是不限。"
        )
    })
    .varying(),
    EngineParameter::whole("lamps.shadows", 0.0, [0.0, MOST_LAMPS as f64], Origin::Engine, || {
        say!(
            "How many lamps cast shadows. Those come first whose light covers most of the picture.",
            "几盏灯能投影。照亮画面最多的几盏优先。"
        )
    }),
    EngineParameter::whole("lamps.shadow_size", 512.0, [128.0, 2048.0], Origin::Engine, || {
        say!(
            "How fine the shadows of lamps are, in texels along the edge of each of the six maps of a lamp.",
            "灯的影子有多细：每盏灯有六张影子图，这是每张的边长。"
        )
    }),
    EngineParameter::number("picture.character_detail", 0.5, [0.0, 1.0], Origin::File("rgl_config.txt", "character_detail"), || {
        say!(
            "How much is seen from afar of people, horses, props and everything else that has coarser levels of detail. With 1, each of these levels begins three tenths farther away than with 0.",
            "远处的人、马、物件和其他带简化模型的东西有多精细。每一级简化模型开始的距离，1 比 0 远三成。"
        )
    }),
    EngineParameter::switch("shadows.scene", true, Origin::File("rgl_config.txt", "enable_environment_shadows"), || {
        say!(
            "Houses, plants and the ground throw shadows. They are drawn once, when the scene begins, so what moves later has none there.",
            "房屋、植物和地面有影子。场景开始时画一次，之后才动的东西不在里面。"
        )
    }),
    EngineParameter::whole("shadows.scene_size", 1024.0, [256.0, 8192.0], Origin::File("rgl_config.ini", "iShadowMapTextureSize"), || {
        say!(
            "How fine the shadows of the scene are. Their picture has twice as many texels along its edge, and covers the whole scene. What is changed here counts from the next scene on.",
            "场景的影子有多细。整个场景用一张影子图，边长是这个数的两倍。改了以后，下一个场景起作用。"
        )
    }),
    EngineParameter::switch("shadows.people", true, Origin::File("rgl_config.txt", "enable_character_shadows"), || {
        say!(
            "People and horses have a shadow on the ground, if they are near the camera.",
            "镜头附近的人和马在地面上有影子。"
        )
    }),
    EngineParameter::number("shadows.people_detail", 0.5, [0.0, 1.0], Origin::File("rgl_config.txt", "character_shadow_detail"), || {
        say!(
            "How good the shadows of people are, and how many have one: some 24 up to 0.5, 48 up to 0.75, and 64 above that.",
            "人的影子有多精细，也决定多少人有影子：不超过 0.5 约 24 人，不超过 0.75 约 48 人，再高约 64 人。"
        )
    }),
    EngineParameter::number("shadows.people_rate", 8.0, [0.0, 30.0], Origin::File("rgl_config.ini", "fFakeCharacterShadowMinUpdateRate"), || {
        say!(
            "How many times in a second the shadow of somebody is drawn anew at least, however far away he is. Near ones are drawn up to 25 times.",
            "一个人的影子每秒至少重画几次，不管多远。近处的每秒最多 25 次。"
        )
    }),
    EngineParameter::switch("shadows.everybody", false, Origin::Engine, || {
        say!(
            "Everything throws shadows on everything, also people on each other, out to 80 metres. They are sharper, and are drawn anew for each picture. This takes the place of the shadows of the original, and large battles take much longer with it.",
            "80 米以内的一切互相投影，人也投在人身上。影子更清晰，每张画面都重画。打开后代替原版的影子，大型战斗会慢很多。"
        )
    }),
    EngineParameter::whole("picture.shows", 0.0, [0.0, 7.0], Origin::Engine, || {
        say!(
            "What is seen: 0 the picture, 1 how far away everything is, 2 where surfaces face, 3 how they move, 4 the light of lamps that cast shadows, 5 where the sun gets to, 6 how much light arrives from all around, 7 where lamps get to.",
            "看什么：0 画面，1 远近，2 表面朝哪边，3 怎样移动，4 能投影的灯照出的光，5 太阳照得到的地方，6 四周的光有多少照进来，7 灯照得到的地方。"
        )
    }),
    EngineParameter::switch("picture.windowed", true, Origin::Program, || {
        say!(
            "The game runs in a window, and otherwise over the whole screen. Alt+Enter changes that.",
            "在窗口里运行，关掉就铺满整个屏幕。按 Alt+Enter 也能切换。"
        )
    }),
    EngineParameter::switch("picture.borderless", false, Origin::Program, || {
        say!(
            "Over the whole screen, the game is a window without a border, and the screen stays as it is. Going to another program is quicker then. Without it, the screen takes the size of `picture.width` and `picture.height`.",
            "铺满屏幕时用没有边框的窗口，屏幕本身不变，切到别的程序更快。关掉时，屏幕换成 `picture.width` 和 `picture.height` 的分辨率。"
        )
    }),
    EngineParameter::whole("picture.width", 0.0, [0.0, 16384.0], Origin::Program, || {
        say!(
            "How many pixels wide the screen is while the game has it to itself. With 0 here or for the height it is as wide and high as before.",
            "游戏独占屏幕时，屏幕宽多少像素。这里或者高是 0 时，宽和高都照桌面的。"
        )
    }),
    EngineParameter::whole("picture.height", 0.0, [0.0, 16384.0], Origin::Program, || {
        say!("The height that belongs to `picture.width`.", "和 `picture.width` 配成一对的高。")
    }),
    EngineParameter::switch("picture.vsync", false, Origin::Program, || {
        say!(
            "Each picture waits until the screen takes one, so that none is torn. There are as many as the screen shows then.",
            "每张画面都等屏幕刷新再换，画面不会撕裂。每秒多少帧就由屏幕决定。"
        )
    }),
    EngineParameter::whole("picture.rate", 90.0, [0.0, 1000.0], Origin::Program, || {
        say!(
            "So many pictures a second at most, and 0 for as many as the computer can make. With `picture.vsync` the screen decides.",
            "每秒最多多少帧，0 是能画多少画多少。开着 `picture.vsync` 时由屏幕决定。"
        )
    }),
    EngineParameter::whole("picture.performance", 2.0, [0.0, 2.0], Origin::Engine, || {
        say!(
            "What the window tells about how fast the game runs: 0 nothing, 1 the pictures a second, 2 that and what the time and the memory go into. Ctrl+F10 turns to the next one.",
            "窗口里显示多少运行情况：0 不显示，1 只有每秒多少帧，2 再加上时间和内存花在哪里。按 Ctrl+F10 换下一种。"
        )
    }),
    EngineParameter::switch("remaster.on", true, Origin::Engine, || {
        say!(
            "Models and textures from the `remaster` folders of plugins, in place of those of the game.",
            "用插件的 `remaster` 文件夹里的模型和贴图代替游戏的。"
        )
    }),
    EngineParameter::whole("remaster.texture_size", 2048.0, [256.0, 4096.0], Origin::Engine, || {
        say!(
            "The longest side of a texture from a `remaster` folder, in pixels. Larger ones are made smaller while a scene loads.",
            "`remaster` 文件夹里的贴图最长的一边，单位是像素。更大的在载入场景时缩小。"
        )
    }),
    EngineParameter::whole("remaster.memory", 1024.0, [64.0, 16384.0], Origin::Engine, || {
        say!(
            "Megabytes that textures from `remaster` folders may take in one scene, in memory while they are read and then on the graphics card. If there are more, the largest are made smaller until they fit.",
            "一个场景里，`remaster` 文件夹的贴图最多占多少 MB，读的时候算内存，读完算显存。超出时先缩小最大的，直到放得下。"
        )
    }),
];

/// What reads the maps of lamps, for the shaders of the engine itself. It wants `lamps`, `lamp_maps`,
/// `lamp_maps_moving` and `shadow_sampler`.
pub const LAMPS: &str = include_str!("lamps.wgsl");

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    const EVENING: &str = include_str!("../../../examples/visuals/evening/visuals.lua");
    const STEPS: &str = include_str!("../../../examples/visuals/evening/steps/evening.wgsl");

    fn example() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/visuals/evening")
    }

    /// The example with another text in place of a part of one of its files.
    fn changed(name: &str, file: &str, from: &str, to: &str) -> Result<Pack, Problem> {
        let folder =
            std::env::temp_dir().join(format!("openwarband-visuals-{name}-{}", std::process::id()));
        for part in ["steps", "presets"] {
            std::fs::create_dir_all(folder.join(part)).unwrap();
        }
        for path in ["visuals.lua", "steps/evening.wgsl", "presets/clear.lua", "presets/hazy.lua"] {
            let mut text = std::fs::read_to_string(example().join(path)).unwrap();
            if path == file {
                assert!(text.contains(from), "{from}");
                text = text.replacen(from, to, 1);
            }
            std::fs::write(folder.join(path), text).unwrap();
        }
        let pack = Pack::read(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        pack
    }

    fn problem(name: &str, file: &str, from: &str, to: &str) -> String {
        changed(name, file, from, to).unwrap_err().to_string()
    }

    #[test]
    fn the_example_says_what_it_does() {
        let pack = Pack::read(&example()).unwrap();
        assert_eq!((&*pack.name.en, &*pack.name.zh), ("Evening", "傍晚"));
        let steps: Vec<_> = pack.steps.iter().map(|step| (&*step.name, step.when)).collect();
        let before = When::Before(Place::Picture);
        assert_eq!(steps, [("evening.shrink", before), ("evening.warm", before)]);
        let bound = |n: usize| pack.steps[n].source.bindings.clone();
        assert_eq!(bound(0), [Binding::View, Binding::Smooth, Binding::Image("color".into())]);
        assert_eq!(
            bound(1)[2..],
            [Binding::Image("color".into()), Binding::Image("small".into()), Binding::Values,]
        );
        let names: Vec<_> = pack.names().collect();
        assert_eq!(names, ["evening.on", "evening.haze", "evening.corners", "evening.tint"]);
        let hazy = &pack.presets[1];
        assert_eq!(hazy.name.zh, "朦胧");
        assert_eq!(
            hazy.values[..3],
            [
                ("evening.haze".into(), vec![0.4]),
                ("evening.haze@night".into(), vec![0.6]),
                ("evening.haze@room".into(), vec![0.3]),
            ]
        );
    }

    #[test]
    fn steps_can_end_the_picture_but_not_follow_it() {
        let from = "before = \"picture\", writes = { \"color\"";
        for place in ["smoothing", "picture"] {
            let to = format!("instead = \"{place}\", writes = {{ \"color\"");
            let pack = changed(place, "visuals.lua", from, &to).unwrap();
            let last = pack.steps.iter().find(|step| step.name == "evening.warm").unwrap();
            assert!(matches!(last.when, When::Instead(_)), "{:?}", last.when);
        }
        let after = "after = \"picture\", writes = { \"color\"";
        let wrong = problem("after", "visuals.lua", from, after);
        assert!(wrong.contains("`instead = \"picture\"`"), "{wrong}");
        let views = changed("views", "visuals.lua", "name =", "name =").unwrap().with_views();
        assert_eq!(views.unwrap().effects.last().unwrap().name, VIEWS);
    }

    #[test]
    fn a_function_that_returns_nothing_writes_by_itself() {
        let writes = "fn shrink(p: Pixel) {\n    textureStore(small, p.at, vec4f(light_at(p.at * 4), 1.0));\n}\n\
            fn unused(p: Pixel) -> vec4f {";
        let pack =
            changed("stores", "steps/evening.wgsl", "fn shrink(p: Pixel) -> vec4f {", writes)
                .unwrap();
        let source = &pack.steps[0].source;
        assert_eq!(source.shape, Shape::Compute);
        assert_eq!(source.bindings[2], Binding::Store("small".into(), 0));
    }

    #[test]
    fn a_name_of_its_own_hides_an_image_of_the_engine() {
        let pack = changed(
            "hides",
            "steps/evening.wgsl",
            "    var sum",
            "    let depth = 1.0;\n    var sum",
        )
        .unwrap();
        assert!(!pack.steps[0].source.reads().any(|name| name == "depth"));
    }

    #[test]
    fn a_step_gets_what_it_names_and_what_that_needs() {
        let lamps = "    sum += vec3f(f32(lamps.count) + lamps.list[0].reach);\n    return vec4f(sum / 4.0, 1.0);";
        let last = "    return vec4f(sum / 4.0, 1.0);";
        let pack = changed("lamps", "steps/evening.wgsl", last, lamps).unwrap();
        assert!(pack.steps[0].source.bindings.contains(&Binding::Lamps));
        let sun = "    sum *= sun_open(world_at(p.uv, depth_at(p.at)), flat_at(p.at));\n    return vec4f(sum / 4.0, 1.0);";
        let pack = changed("sun", "steps/evening.wgsl", last, sun).unwrap();
        let bindings = &pack.steps[0].source.bindings;
        assert!(
            bindings.contains(&Binding::SunMaps)
                && bindings.contains(&Binding::Image("depth".into()))
        );
        assert!(!bindings.contains(&Binding::Lamps));
    }

    #[test]
    fn mistakes_name_the_file_the_line_and_a_way_out() {
        let shader = "steps/evening.wgsl";
        let wrong = problem("typo", shader, "light_at(p.at), around", "light_at(p.at), arround");
        assert!(
            wrong.starts_with("steps/evening.wgsl:25: ") && wrong.contains("arround"),
            "{wrong}"
        );
        let wrong = problem("run", "visuals.lua", "run = \"warm\"", "run = \"warn\"");
        assert!(
            wrong.contains("no function `warn`") && wrong.contains("Did you mean `warm`?"),
            "{wrong}"
        );
        let wrong = problem(
            "place",
            "visuals.lua",
            "before = \"picture\", writes = { \"color\"",
            "before = \"scene\", writes = { \"color\"",
        );
        assert!(
            wrong.starts_with("visuals.lua:13: `color` is only there after `scene`"),
            "{wrong}"
        );
        let wrong = problem("format", "visuals.lua", "rgba16float", "rgba32float");
        assert!(wrong.contains("visuals.lua:5: there is no `rgba32float` here"), "{wrong}");
        let wrong = problem(
            "gives",
            shader,
            "fn warm(p: Pixel) -> vec4f {",
            "fn warm(p: Pixel, more: f32) -> vec4f {",
        );
        assert!(
            wrong.starts_with("steps/evening.wgsl:16: ")
                && wrong.contains("fn warm(p: Pixel) -> vec4f"),
            "{wrong}"
        );
        let wrong = problem("preset", "presets/hazy.lua", "evening.corners", "evening.corner");
        assert!(
            wrong.starts_with("presets/hazy.lua: ")
                && wrong.contains("Did you mean `evening.corners`?"),
            "{wrong}"
        );
        let wrong = problem("moment", "presets/hazy.lua", "night =", "nigt =");
        assert!(
            wrong.starts_with("presets/hazy.lua:4: ") && wrong.contains("Did you mean `night`?"),
            "{wrong}"
        );
    }

    #[test]
    fn nothing_outside_of_the_folder_is_read() {
        for path in [
            "../evening.wgsl",
            "/etc/x.wgsl",
            "C:x.wgsl",
            "steps\\\\evening.wgsl",
            "steps/con.wgsl",
            "steps/../x.wgsl",
        ] {
            let wrong = problem("outside", "visuals.lua", "steps/evening.wgsl", path);
            assert!(wrong.contains("cannot be the name of a file"), "{path}: {wrong}");
        }
    }

    #[test]
    fn an_author_cannot_bind_or_loop_for_ever() {
        let with = |text: &str| {
            problem("binds", "steps/evening.wgsl", "fn shrink", &format!("{text}\nfn shrink"))
        };
        assert!(with("@group(0) @binding(0) var<uniform> mine: vec4f;").contains("attributes"));
        let forever =
            "    loop { sum += 0.1; if sum.x < 0.0 { break; } }\n    return vec4f(sum / 4.0, 1.0);";
        let pack =
            changed("loops", "steps/evening.wgsl", "    return vec4f(sum / 4.0, 1.0);", forever)
                .unwrap();
        let source = &pack.steps[0].source;
        let mut module = naga::front::wgsl::parse_str(&source.text).unwrap();
        source.bound(&mut module);
        let counts = module
            .global_variables
            .iter()
            .any(|(_, global)| global.name.as_deref() == Some("steps_of_loops"));
        assert!(counts);
    }

    #[test]
    fn what_only_one_interface_can_do_is_a_mistake() {
        let last = "    return vec4f(sum / 4.0, 1.0);";
        let looped = "    var each = vec4f(0.0);\n    for (var n = 0; n < 4; n++) {\n        each[n] = 1.0;\n    }\n    return each;";
        let wrong = problem("each", "steps/evening.wgsl", last, looped);
        assert!(
            wrong.starts_with("steps/evening.wgsl:15: ")
                && wrong.contains("put(numbers, n, value)"),
            "{wrong}"
        );
        let put = looped.replace("each[n] = 1.0", "each = put(each, u32(n), 1.0)");
        changed("put", "steps/evening.wgsl", last, &put).unwrap();
    }

    #[test]
    fn only_files_are_read_and_only_so_much_of_them() {
        let file = "steps/evening.wgsl";
        for name in ["con", "com0", "lpt9"] {
            let wrong = problem(name, "visuals.lua", file, &format!("steps/{name}.wgsl"));
            assert!(wrong.contains("cannot be the name of a file"), "{wrong}");
        }
        let wrong =
            problem("long", file, "//! haze", &format!("//{}\n//! haze", " ".repeat(1 << 20)));
        assert!(wrong.contains("has more than 1048576 bytes"), "{wrong}");

        let folder =
            std::env::temp_dir().join(format!("openwarband-visuals-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("visuals.lua")).unwrap();
        let wrong = Pack::read(&folder).unwrap_err().to_string();
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(wrong.contains("visuals.lua is no file"), "{wrong}");
    }

    #[test]
    fn images_have_a_limit() {
        let with = |count: usize, about: &str| {
            let more = |n| format!("more_{n} = {{ format = \"rgba16float\", {about} }}, ");
            (0..count).map(more).collect::<String>() + "small = "
        };
        // One of them has 63 MB with a picture of 3840 x 2160, or 32 MB if it is fixed.
        let fixed = "keeps = true, size = { 2048, 2048 }";
        for (count, about) in [(17, ""), (13, "levels = 8"), (9, "keeps = true"), (16, fixed)] {
            let name = format!("many{count}");
            let wrong = problem(&name, "visuals.lua", "small = ", &with(count, about));
            assert!(wrong.contains("1024 MB"), "{about}: {wrong}");
        }
        changed("some", "visuals.lua", "small = ", &with(16, "")).unwrap();
        assert!(EVENING.contains("small") && STEPS.contains("//! haze"));
    }
}
