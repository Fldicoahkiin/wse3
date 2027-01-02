//! A module that is played, and plugins that call its operations.

#[path = "../../script/tests/scripts/support.rs"]
#[allow(dead_code)]
mod small;
#[allow(dead_code)]
mod support;

use openwarband_play::{Choice, ENGINE, Host, Module, Play, STACK, Ticks, World};
use small::Module as Small;
use support::{Folder, log, steps, tap};

/// A game with a module and one plugin.
fn game(folder: &Folder, module: Small, plugin: &str) -> Play {
    module.write(&folder.0.join("modules/Small"));
    folder.write("plugins/test/main.lua", plugin);
    let mut options = folder.options();
    options.folders = vec![folder.0.join("plugins")];
    let module = Module::open(&folder.0.join("modules/Small")).unwrap();
    Play::new(Host::with_world(options, |world: &mut World| world.enter(module)).unwrap())
}

/// What a plugin prints when the campaign has begun and it does this in the second step.
fn printed(name: &str, module: Small, plugin: &str) -> Vec<String> {
    let folder = Folder::new(name);
    let plugin = format!(
        "plugin.on_step(function(step)\nif step.number ~= 2 then return end\n{plugin}\nend)"
    );
    let mut play = game(&folder, module, &plugin);
    steps(&mut play, 1);
    log(&mut play);
    steps(&mut play, 1);
    log(&mut play)
}

#[test]
fn operations_give_their_results_as_in_wse2() {
    let lines = printed(
        "module-results",
        Small::default(),
        "print(game.store_add(0, 2, 3))
        print(game.op.store_add(2, 3))
        print(game.op.val_add(7, 1))
        print(game.eq(1, 2))
        print(game.assign(0, 9))
        print(game.display_message('hello'))
        game.op.make_default()
        print(game.store_add(4, 4))
        print(game.execOperation('store_add', 0, 1, 1))",
    );
    // The result, whether it holds, and 0 behind them. What the module says comes behind the plugins.
    let wanted = ["5\t0", "5\t0", "8\t0", "false\t0", "9\t0", "0", "8\t0", "2\t0", "hello"];
    assert_eq!(lines, wanted);
}

/// Newer ones push out older ones.
#[test]
fn as_many_messages_are_on_the_screen_as_the_module_says() {
    let shown = |name: &str, settings: &'static str| -> Vec<String> {
        let folder = Folder::new(name);
        let module = Small::default().file("module.ini", move |_| settings.into());
        let plugin = "plugin.on_step(function(step)
            if step.number == 2 then for n = 1, 30 do game.display_message('line ' .. n) end end
        end)";
        let mut play = game(&folder, module, plugin);
        steps(&mut play, 4);
        let world = play.plugins.world();
        let screens = world.module.as_ref().unwrap().machine.screens.screens();
        let parts = screens.iter().flat_map(|screen| screen.parts());
        let lines = parts.filter(|part| part.text.starts_with("line "));
        lines.map(|part| part.text.clone()).collect()
    };
    let mut three = shown("module-messages", "maximum_number_of_notification_messages = 3\n");
    three.sort();
    assert_eq!(three, ["line 28", "line 29", "line 30"]);
    // 100 is what the original has without the line.
    assert_eq!(shown("module-all-messages", "module_name = Small\n").len(), 30);
}

#[test]
fn registers_variables_and_scripts_have_names() {
    let module = Small::default()
        .script("game_start", "assign $begun 41")
        .script("doubles", "store_script_param :x 1\nstore_mul reg0 :x 2\ngt :x 0");
    let lines = printed(
        "module-names",
        module,
        "game.gvar.begun = game.gvar.begun + 1
        print(game.gvar.begun)
        game.reg5 = 6
        print(game.reg5, game.reg[5])
        game.s3 = 'x is {reg5}'
        print(game.s3, game.sreg[3])
        print(game.call_script(game.script.doubles, 4), game.reg0)",
    );
    assert_eq!(lines, ["42", "6\t6", "x is 6\tx is 6", "0\t8"]);
}

#[test]
fn what_the_player_decides_is_done_or_the_reason_comes_back() {
    let lines = printed(
        "module-manage",
        Small::default(),
        "game.troop_set_attribute_points(0, 1)
        local before = game.op.store_attribute_level(0, 1)
        print(game.manage.raise_attribute(0, 1) - before)
        print(game.op.store_attribute_level(0, 1) - before)
        print(game.manage.raise_attribute(0, 1))
        print(select(2, game.manage.raise_attribut(0, 1)))",
    );
    assert_eq!(lines[..3], ["1", "1", "nil\tnot enough points"]);
    assert!(lines[3].contains("Did you mean `raise_attribute`?"), "{}", lines[3]);
}

#[test]
fn mistakes_have_the_line_in_which_they_are() {
    let folder = Folder::new("module-mistakes");
    let lines = [
        ("game.store_ad(1)", "Did you mean `store_add`?"),
        ("game.store_add(0, 1.5, 2)", "whole numbers, not 1.5"),
        ("game.gvar.begin = 1", "no global variable `begin`"),
        ("return game.reg300", "there is no register 300"),
        ("return game.script.other", "no script `other`"),
        ("game.str_store_string(300, 'x')", "there is no register s300"),
    ];
    let calls = lines.map(|(line, _)| format!("print(pcall(function() {line} end))"));
    let plugin = format!("plugin.on_step(function()\n{}\nend)", calls.join("\n"));
    let mut play = game(&folder, Small::default().script("game_start", "assign $begun 1"), &plugin);
    steps(&mut play, 1);
    let found = log(&mut play);
    for (at, (line, wanted)) in lines.iter().enumerate() {
        assert!(
            found[at].starts_with(&format!("false\ttest/main.lua:{}: ", at + 2)),
            "{line}: {}",
            found[at]
        );
        assert!(found[at].contains(wanted), "{line}: {}", found[at]);
    }
}

#[test]
fn a_picture_changes_nothing_in_the_module() {
    let folder = Folder::new("module-picture");
    let plugin = "plugin.on_frame(function() print(game.reg0) print(pcall(function() game.reg0 = 1 end)) end)";
    let mut play = game(&folder, Small::default(), plugin);
    steps(&mut play, 1);
    let lines = log(&mut play);
    assert_eq!(lines[0], "0");
    assert!(lines[1].contains("change the game in plugin.on_step"), "{}", lines[1]);
}

#[test]
fn without_a_module_a_plugin_is_told_how_to_get_one() {
    let folder = Folder::new("module-none");
    folder.write("test/main.lua", "print(pcall(function() return game.reg0 end))");
    assert!(log(&mut folder.play())[0].contains("start the game with --campaign"));
}

#[test]
fn keys_open_a_presentation_and_its_mistakes_are_told_once() {
    let folder = Folder::new("module-keys");
    let module = Small::default()
        .script("game_start", "assign $opened 0\nstart_presentation 0")
        .script("load", "val_add $opened 1")
        .script("run", "key_clicked 36\nval_add $opened 10\nstr_store_string 300 \"x\"");
    let module = module.file("presentations.txt", |module| {
        let (load, run) = (module.operations("load"), module.operations("run"));
        format!("presentationsfile version 1\n 1\nprsnt_one 0 0 2\n-60.000000  {load} \n-61.000000  {run} \n\n")
    });
    let mut play = game(&folder, module, "");
    let opened = |play: &Play| {
        let world = play.plugins.world();
        world.module.as_ref().unwrap().machine.state.globals[0]
    };
    steps(&mut play, 2);
    assert_eq!(opened(&play), 1);
    for wanted in [11, 21] {
        let now = play.clock().now().seconds();
        tap(&mut play.input, "j", now, 0.01);
        steps(&mut play, 3);
        assert_eq!(opened(&play), wanted);
    }
    let wrong = [
        "prsnt_one, trigger 1, operation 2 (str_store_string): there is no register s300 for texts",
    ];
    assert_eq!(log(&mut play), wrong);
}

#[test]
fn module_ini_changes_rules_of_the_engine_and_the_player_has_the_last_word() {
    let folder = Folder::new("module-ini");
    let module = Small::default()
        .file("module.ini", |_| "hero_wounded_treshold = 40\n".into())
        .script("game_start", "troop_set_health trp_1 30\nassign $weak 0")
        .script("ask", "assign $weak 0\ntroop_is_wounded trp_1\nassign $weak 1");
    let mut play = game(&folder, module, "plugin.on_step(function() game.call_script('ask') end)");
    let weak = |play: &mut Play| {
        steps(play, 2);
        let world = play.plugins.world();
        world.module.as_ref().unwrap().machine.state.globals[0]
    };
    assert_eq!(weak(&mut play), 1);
    play.set(ENGINE, "troop.wounded_hero", Choice::Number(20.0)).unwrap();
    assert_eq!(weak(&mut play), 0);
}

#[test]
fn the_same_input_gives_the_same_game() {
    std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(|| {
            let results = ["module-same-1", "module-same-2"].map(|name| {
                let folder = Folder::new(name);
                let module =
                    Small::default().script("game_start", "store_random_in_range $r 0 1000000");
                let mut play = game(
                    &folder,
                    module,
                    "plugin.on_step(function() game.store_random(0, 100) end)",
                );
                play.record();
                (0..20).for_each(|_| _ = play.frame(Ticks::STEP));
                play.recording().unwrap().results
            });
            assert_eq!(results[0], results[1]);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn a_mission_that_cannot_be_shown_leads_back_and_the_log_says_why() {
    let folder = Folder::new("module-refused");
    let module = Small::default()
        .script("game_start", "")
        .script("go", "set_jump_mission 0\njump_to_scene 12345 0");
    let plugin = "plugin.on_step(function(step)\nif step.number ~= 2 then return end\ngame.call_script(game.script.go)\ngame.change_screen_mission()\nend)";
    let mut play = game(&folder, module, plugin);
    play.plugins.world_mut().module.as_mut().unwrap().shows_scenes = true;
    steps(&mut play, 1);
    assert!(play.plugins.world().mission_wanted().is_none());
    steps(&mut play, 1);
    let why = play.plugins.world().mission_wanted().unwrap().unwrap_err();
    assert!(why.en.contains("scene 12345, which does not exist"), "{}", why.en);
    log(&mut play);
    play.plugins.refuse_mission(&why.en);
    assert!(play.plugins.world().mission_wanted().is_none());
    assert_eq!(log(&mut play), [why.en]);
    // The game goes on, and does not ask for it again.
    steps(&mut play, 5);
    assert!(play.plugins.world().mission_wanted().is_none());
    assert!(play.plugins.world().mission().is_none());
}
