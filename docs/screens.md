# Screens

[README](../README.md) · [Roadmap](roadmap.md) · [Plugins in Lua](script.md) · [Surfaces](surfaces.md) · [AI interface](ai.md) · **Screens** · [中文](zh-CN/screens.md)

Presentations, menus and dialogs of a module work as they are, and look as in the original. Screens that the original has built in, such as the inventory, the character and the bar of health, can be changed in one spot or replaced as a whole.

- [ ] Items on a screen, and the weapons that people in a small scene have at the belt and on the back, are not drawn yet.
- [ ] Screens that a plugin opens by itself, and editing while you play, are still to be made, and are described here as they will be.

Contents:

- [Parts](#parts)
- [Screens that the original has built in](#original)
- [Writing a screen](#ways)
- [Changing somebody else's screen](#changing)
- [Texts](#text)
- [Changing a screen while you play](#editing)
- [Limits](#limits)
- [The rules of the original](#rules)
- [Where each operation goes](#operations)

<a id="parts"></a>
## Parts

A screen is made of parts, and parts can hold other parts. There are four basic ones:

| Part | Draws | Used for |
|---|---|---|
| `box` | Nothing itself. It holds parts, cuts off what is beyond it, scrolls, and sets them in rows, columns or a grid | Lists, the slots of the inventory |
| `text` | A text | Labels, numbers, the words in a box to type into |
| `picture` | A mesh or texture of the game, a plain colour, or a [surface](surfaces.md) by an author | Backgrounds, buttons, the bar of health |
| `view` | A small scene with a camera and lights of its own: people, items, banners | Portraits, the figure in the inventory, coats of arms |

Any part can be pressed, dragged, dropped, typed into and chosen. Buttons, sliders, check boxes and lists that open are put together from these four in [controls.lua](../crates/screens/original/controls.lua). `screens/controls.lua` of a module or a plugin replaces those that it has, on every screen and in presentations.

Coordinates are those of the original: the screen is 1000 wide and 750 high, from its lower left corner. There are two sizes: `scale` is times the natural size, and `size` is a width and a height. A screen of your own can count from the upper left instead, and says how it fits other shapes of windows: stretched as in the original, with its proportions kept, or held to one side.

Keyboard and gamepad move between parts that can be pressed, to the nearest one in that direction, or to the one that the screen names.

<a id="original"></a>
## Screens that the original has built in

The main menu, saved games, options, game menus and dialogs are files that come with the engine: [main_menu.lua](../crates/screens/original/main_menu.lua), [load_game.lua](../crates/screens/original/load_game.lua), [options.lua](../crates/screens/original/options.lua), [menu.lua](../crates/screens/original/menu.lua) and [talk.lua](../crates/screens/original/talk.lua). Put a file of the same name into the folder `screens/` of your module or of a plugin, and it takes the place of the original one. A saved change is seen at once. With a mistake in it, the log names the line, and the original one is back until it is put right.

This is all of a game menu:

```lua
-- screens/menu.lua
return {
	dark = true,

	{ "picture", mesh = "load_window" },
	{ "picture", name = "background", mesh = "{background}" },
	{ "view", name = "drawing", tableau = "{tableau}", value = "{value}", at = { "{x}", "{y}" }, scale = "{size}" },
	{ "text", name = "said", at = { "({game_menu_width} or 0.65) * 500 + 9.4", 688.6 },
		size = { "({game_menu_width} or 0.65) * 1000", 0 }, align = "top center", scale = 1.2, colour = "{colour}" },
	{ "box", name = "choices", below = "said", at = { "({game_menu_width} or 0.65) * 500 + 7.3", 35 }, size = { 0, 240 },
		flow = "down", step = 40, each = { "button", text = "{text}", press = "choose", align = "center", scale = 1.2,
			colour = "{colour}", over = 0x59FF52 } },
}
```

The engine gives a screen what it shows, by name. A part of that name shows it instead of what the file has, and `{name}` puts it into a text or a number. All lines of the module's `game_variables.txt` are given as well, so a module that moves the main menu there moves it here. Numbers can be worked out: `"({game_menu_width} or 0.65) * 1000"` counts with 0.65 if the module does not have that line. There are `+ - * /`, parentheses and `or`, and names can be put together, such as `{initial_{key}_button_position_x}`. The lines of a box are given as well. `each` is what one of them looks like, and there `{text}` is the `text` of that line.

| Screen | Is given | Presses |
|---|---|---|
| `main_menu` | `version` of the engine; `plugins`: which of them run; `notice`: what the player should know before he plays, such as that the last start failed; `background`: the picture that the module has in `meshes.txt` as `main_menu_background` | `new_game`, `load_game`, `custom_battle`, `options`, `credits`, `quit` |
| `load_game` | `saves` with `title`, `day`, `time` and `slot`, the name of the file, `trouble`: why one could not be loaded, and `missing`: 1 if plugins are missing that it was saved with, and otherwise 0 | `choose_save`, `restore`, `restore_all_the_same`, `delete_save`, `back` |
| `options` | The present value of each option and of each [parameter](parameters.md), by its own name, and `keys` with `text`, `first` and `second` | `done` |
| `menu` | `said`, `choices` with `text`, `colour` and `background` if the module has chosen them, and `tableau` with `value`, `x`, `y` and `size` where a script has put one | `choose` |
| `talk` | `speaker`, `face`: the number of the troop that speaks, `said`, `answers` with `text`, and an empty `hint` where there are answers | `answer`, `go_on` |
| `map` | `date` and `time`, `doing`: what the party of the player does while it goes nowhere, and `heading` and `tilt`: how many degrees the view is turned to the left of north, and how far it looks down | `camp`, `reports`, `notes`, `inventory`, `character`, `party` |
| `character` | What the character has, see the head of the file | `raise_attribute`, `raise_skill`, `raise_proficiency`, `reset`, `next_hero`, `previous_hero`, `done` |
| `inventory` | What lies on both sides, what it costs, and what is told about the thing under the pointer, see [below](#goods) | `bag`, `theirs`, `own_0` to `own_9`, `their_0` to `their_8`, `done` |
| `party` | Members and prisoners on both sides, and everything about the one that is chosen, see [below](#goods) | `go_over`, `move_up`, `move_down`, `promote`, `talk_to`, `divisions`, `show_upgrades`, `reset`, `done` |
| `divisions` | `divisions` with `text`, and `division`: the one that the chosen troop is in. `name` in the state is its new name | `classify`, `rename_class`, `close` |
| `notes` | `keys` with `text` and `key`, and `title`, `text` and a tableau for the one that is chosen | `note_before`, `note_after`, `turn_page`, `done` |
| `escape` | `off`, a `_` when the game cannot be saved | `options`, `save`, `save_as`, `save_and_leave`, `leave`, `done` |
| `save_game` | `saves` as for `load_game`, with `used`, and one free row | `name_save`, `keep_save`, `drop_save`, `done` |
| `battle` | `health`, `horse_health`, `rides`, `shoots`, `ammo`, `has_shield`, `shield`, `crosshair`, `name` and `hint`. `show_hud` of scripts takes it away | |
| `question` | `question`, `yes` and `no` of `question_box`, or of what the inventory asks before it closes | `say_yes`, `say_no` |
| `messages` | `messages` with `text`, `colour` and `age` in seconds | |
| `loading` | `share`, `said`, `hint`, `hint_number` and `background`, the picture that the module has in `meshes.txt` as `loading_background` | |
| `performance` | The [numbers of how fast the game runs](script.md#performance), named at the beginning of [performance.lua](../crates/screens/original/performance.lua). It lies over everything else but the question about opening a page | |

A press does the same on every screen, so a game menu can have a button for `quit`. A button with a press that nobody takes is off.

`load_game` knows from `chosen` in the state of the page which game is meant. Saved games are kept in the present [setup](plugins.md#setups) of the module, each in a file, and `auto_save` of scripts goes there too.

- [ ] `tutorial` and `multiplayer` are off.
- [ ] Nobody can choose a face yet. A new character gets the usual one.
- [ ] Links in notes are plain words.
- [ ] Over a scene, an arrow stands for all ammunition, and there are no signs over the heads of friends.
- [ ] In battles Escape ends the game.
- [ ] The grey lines of the options do nothing yet. Keys can be seen, and not changed.
- [ ] The screen of saved games lies as `game_variables.txt` says, and has not been compared with the original.

What stands at the beginning of a file:

| | |
|---|---|
| `dark = true` | Nothing of the game is seen behind it |
| `shape = 16 / 9` | Keeps these proportions, in the middle of the window. Without it, it is stretched as in the original |
| `press = "go_on"` | A press on anything that is no button |
| `start = { page = "battle" }` | The state of the page when it opens. The names are yours |

What a part can have:

| Part | | |
|---|---|---|
| All | `name`, `at`, `scale`, `alpha`, `tooltip` | `scale` is one number, or one across and one up |
| | `colour` | `0xRRGGBB`, or red, green and blue from 0 to 1. A mesh takes it as light |
| | `follows` | It lies at the pointer, and `at` counts from there |
| | `when` | It is there only while the state of the page is like this, such as `when = { page = "sound" }` |
| `picture` | `mesh`, `size` | A name in the files, or a number in `meshes.txt`. With `size` it is stretched to that width and height, whatever its own are |
| `text`, `button` | `text` | Words, or `{ name = "ui_options", en = "Options", zh = "选项" }`: the text of that name in the language files, or else that of the language. What stands behind takes the place of each `%d` and `%s`: `{ name = "ui_xp", en = "Experience: %d", "{experience}" }` |
| | `size`, `align` | How wide its lines are, and `left`, `center` or `right`. With `top` it hangs from its place, and otherwise it grows upwards |
| | `rim`, `single` | With a rim. On one line, however long it is |
| `text`, `box` | `frame` | Something dark behind the words, with ornaments at its corners, as behind names of people. It is as large as they need, and stays on the screen if it `follows` |
| `button` | `press` | What it is called when it is pressed |
| | `style` | `game`, `in_game`, `answer`, `tab` or `saved_game` for one with a frame, `short`, `medium` and `long` for those that begin at their place, `page_tab`, `member`, `plus`, `slot` and `worn`, a slot with no picture of its own, and `map` for the bar of the map |
| | `drag` | It tells its press at once, and again where it is let go |
| | `reads` | What an AI reads it as if no words stand on it |
| | `turn`, `on` | The state that the page has after it is pressed, and the one in which it looks pressed. Turning pages needs no code |
| | `over`, `off` | Its colour under the pointer, and while it is off |
| `slider`, `number` | `change`, `least`, `most` | Which option or parameter it changes, and the least and the most. With a name that is not there it is grey |
| `slider` | `step` | How far it is from one value to the next, 1 if it is left out |
| `check` | `change` | On or off |
| `input` | `write`, `most`, `secret`, `style` | A field for letters. What is written into it has the name `write` in the state of the page. How many letters it takes, stars in their place, and `style = "plate"` for the wide one of the character |
| `choice`, `list` | `change`, `items` | One of several, turned over with arrows or chosen from a list that opens. The value is its place, from 0. With `each = "sizes"` in `items`, each line of `sizes` that the page is given adds one more, with its `text` |
| `view` | `size`, `person` | How large it is, and the number of a troop. Without anybody it is not there |
| | `from`, `toward`, `fov` | Where the camera is, where it looks, and how many degrees it sees from below to above. He stands at `{ 0, 0, 0 }`, looks along +Y, and Z is up. In metres |
| | `ambient`, `sun`, `shines` | The colour of the light from all sides and of the sun, and the way that it shines |
| | `action`, `without` | What he does, by its name in `actions.txt`, and what he leaves out: `weapons`, `head`, `body`, `feet`, `hands`, `full_helmet` |
| | `tableau`, `value` | In place of a person: a number in `tableau_materials.txt`, and what its script is told |
| | `item`, `modifier` | In place of a person: a number in `item_kinds1.txt`, and whether it is rusty, heavy and so on. It is as large as the view. Below 0 there is nothing |
| `box` | `each`, `lines`, `step` | One line, the lines if nobody gives any, and how far it is from one to the next. They go down from the upper edge. If there are too many they begin higher, so that the last one stays in the box. Without `each`, the parts of the box itself lie like this |
| | `flow`, `columns` | `"down"`, `"up"` with the last line at the foot of the box, or `"grid"` with so many in a row. Then `step` has two numbers, across and down |
| | `below` | The name of a text before it. The lines go down if it reaches them, as far as the box has room |
| | `size`, `scroll`, `bar` | How large it is. With `scroll` it cuts off what is beyond it, and scrolls. `bar` is how many times as wide the bar is |

<a id="goods"></a>
The inventory is one page for five windows: the things of the player with places to throw them away, what was found, trade, a chest in a scene, and the equipment of a companion. The party is one page for eight: to send people away on the map or in a scene, to change or to give them, to take along who was found behind a battle, to hire, and to sell prisoners. `kind` says which one is open, by the numbers that `wse_window_opened` has for them. What may go where and what it costs is decided by the engine, so a page of yours can look like anything and breaks no rule.

An item is drawn from its model, once for each look that it has: its modifier, the arms on it, and the meshes and materials that scripts give it in `ti_on_init_item`. Whenever the player does something, those triggers are asked again, and what has come out otherwise is drawn anew. A merchant with a hundred things shows them within a few pictures.

In a scene, the player has on him what lies in his ten places as soon as the window of things closes. His hands are empty then, but in a battle and in the arena he holds his first weapon and his first shield. In missions with `mtf_synch_inventory` his places show, as soon as it opens, what he has left: his arrows, what his shield can still take, what he has picked up and what he has dropped. When the scene is over, all of his things are as they were before, and so is whatever he has done with them in windows. If the equipment of somebody was opened from a talk, everybody of that troop who is in the scene changes with him.

Some things are really gone or worse after a scene of a campaign:

- Thrown weapons with `itp_remove_item_on_use`, one for each throw. A hero of his party loses them only if he has thrown all of them in one mission, and otherwise has all of them again.
- The horse on which the player came, if it dies under him in a mission with `mtf_battle_mode`. In one of five cases it is lame from then on. A lame or swaybacked one is lost as often, if the mission has `mtf_synch_inventory` as well. Horses with `itp_unique` are spared.

Arrows, bolts, shields and all other thrown weapons of the player are full again after each mission, and his bullets are not. Everybody else has everything again.

What `inventory` is given:

| | |
|---|---|
| `kind` | 0 for the player's own things, 1 for what was found, 2 for trade, 3 for a chest, 4 for a companion |
| `bag`, `theirs` | The places of both sides, a line for each: `item`, which is -1 where nothing lies, `modifier`, `name` and `is_empty` |
| `own_0` to `own_9`, `their_0` to `their_8` | The items at hand: four weapons, the head, the body, the feet, the hands, the horse and the food. The same with `_modifier`, `_name` and `_is_empty` behind it |
| `carried`, `carried_modifier` | What the player holds at the pointer, or -1 |
| `has_about`, `about` | Whether a thing lies under the pointer, and the lines about it with `text`, `scale` and `colour` |
| `name`, `money`, `person`, `armor` | About the player. `armor` has lines with `text`. The same with `their_` is about the other side |
| `owes` | What has to be paid in the end |
| `trades`, `is_companion`, `has_food` | 1 if it is so. `has_food` is whether there is a place for food |

What `party` is given:

| | |
|---|---|
| `kind` | 0 to send people away, 1 and 6 to change them, 2 to sell prisoners, 3 to hire, 4 behind a battle, 5 the same as 0 in a scene, 7 to give them |
| `members`, `prisoners`, `theirs`, `their_prisoners` | The rows with `key`, `text` and `colour` |
| `size`, `room`, `prisoner_size`, `prisoner_room`, `party_morale`, `money`, `weekly_cost` | About the party |
| `has_other`, `their_name`, `their_prisoners_name` | 0 while people are sent away and `skills` has the place of the other side, and what stands above its rows |
| `skills` | What the heroes are best at, while people are sent away: lines with `text`, `value` and `is_hero` |
| `person`, `person_name`, `wage`, `morale`, `note`, `class` | About the row whose `key` is `chosen` in the state of the page |
| `can_rise`, `ready`, `upgrades` | Whether anybody of it can be promoted, how many, and lines with `text` and `cost` for what they can become |
| `go_text` | What stands on the button for `go_over` |
| `no_up`, `no_down`, `no_talk`, `no_go` | `_` for a press that cannot be used now, to be put behind its name |
| `has_go`, `has_wage`, `has_morale`, `has_class`, `has_upgrades` | 1 if there is something of this kind to show |

A part with `drag` tells its press twice: with the value 1 at once, and with 0 where the button of the mouse comes up over another one. What `follows` the pointer shows what is being carried:

```lua
{ "box", name = "bag", at = { 690, 90 }, size = { 264, 560 }, scroll = true, flow = "grid", columns = 3, step = { 88, 88 },
	each = { "box",
		{ "button", style = "slot", scale = 0.88, press = "bag", drag = true, reads = "{name}" },
		{ "view", item = "{item}", modifier = "{modifier}", size = { 88, 88 } } } },
{ "view", item = "{carried}", modifier = "{carried_modifier}", size = { 176, 176 }, follows = true },
```

- [ ] The options list the settings of every plugin and the parameters of visual packs, made from what they have registered: a slider for a number, and a box to turn over for a choice. Plugins need no screen for them.

<a id="ways"></a>
## Writing a screen

A plugin has its own screens in `screens/` too. What they do is in `main.lua`. A dialog:

```lua
-- screens/dialog.lua
return {
	{ "view", name = "speaker", at = { 0, 0 }, size = { 1000, 750 } },
	{ "picture", mesh = "conversation_window", at = { 190, 30 } },
	{ "text", name = "said", at = { 215, 240 }, size = { 560, 0 }, align = "top left" },
	{ "box", name = "answers", at = { 215, 40 }, size = { 560, 110 }, scroll = true, flow = "down",
		each = { "button", text = "{text}", press = "answer" } },
}
```

```lua
-- main.lua
local dialog = plugin.screen("screens/dialog")
dialog:set("said", "You come at the right time.")
dialog:set("answers", { { text = "What is it?" }, { text = "Farewell." } })
dialog:on("answer", function(row) … end)
dialog:open()
```

The code finds parts by their `name` and gives them something to show. `each` is what one line looks like. There are as many of them as lines are given, and `{text}` stands for `text` in that line. `press` is the event that is sent when it is pressed, and `on` receives it.

At its beginning, the file says which keys belong to the screen while it is open and which stay with the game, whether the game pauses, and whether Escape closes it.

<a id="changing"></a>
## Changing somebody else's screen

A module or a plugin has a file `changes/<screen>.lua` with nothing but the changes. Parts are meant by their names. Those of presentations have none, and are meant by the order in which they were made:

```lua
-- changes/talk.lua
return {
	{ "said", scale = 1.2 },
	{ remove = "hint" },
	{ after = "answers", { "button", text = { zh = "稍后再说", en = "Later" }, press = "go_on" } },
}
```

`before` puts parts under another one, and `after` over it.

The page that asks whether an address may be opened in the browser belongs to the engine alone. A file for it has no effect, it takes nothing from the module, and while it is open nothing else can be touched.

The module comes first, and then the plugins in their order. Where two change the same thing the later one counts. Whoever has the whole screen in `screens/` also replaces the changes of those before.

- [ ] The log says who changed what of whom.
- [ ] Parts of presentations are changed as well.

<a id="text"></a>
## Texts

- A text is written as `{ zh = …, en = … }`, or as a name in the language files of the module.
- The Chinese texts of the game have a space behind each letter, which sets them apart. In your files you need none, the engine adds them.
- Fonts of the original are used as `font_data.xml` and `font.dds` say. The Chinese one has 6,763 Chinese letters of 36 points and no rim.
- Vector fonts come from the module, a plugin or the system. They are sharp at any size, with rims and shadows as thick as you like, and fill in for letters that a font of the original does not have.
- The option "Sharp texts" draws with a vector font but leaves every letter the room it has in the original, so nothing moves. It is off by default.
- Screens of your own break lines as Unicode has it: Chinese between any two letters, and never before a comma. Presentations break them as the original does.
- Boxes take Chinese from the input method of the system. What is being spelled is seen in the box, and the list to choose from follows the cursor. This goes for Windows, Linux and macOS.

<a id="editing"></a>
## Changing a screen while you play

While the game runs, a key turns editing on. A part that you click can be moved, resized, and given other words and colours. The numbers in the file change, and comments and spaces stay, as when [trying numbers](effects.md#numbers).

In a presentation, a place that stands in the script as a number is changed in the file of the module, and you get it in the words of the module system to paste into the source. If the script works the place out, a line in `changes` is written instead, with the reason.

An AI uses the same commands. It can also read the name, words and place of each part on a screen, and whether it can be pressed, and presses by name without guessing places.

<a id="limits"></a>
## Limits

| | At most |
|---|---:|
| Parts of a screen | 20,000 |
| Things to choose from in a list | 20,000 |
| A text | 1 MB |
| All texts of a screen | 4 MB |
| Screens that are open | 64 |
| Windows and presentations that scripts have asked for and that nobody has opened yet. Then the oldest go, and no script is stopped | 64 |

A script that wants more is stopped, with the reason.

<a id="rules"></a>
## The rules of the original

Public descriptions do not say these. They were read from pictures of the running original, with the Chinese and with the Latin font, and places are right to a twentieth of a unit. The unit is a thousandth of the width of the screen.

| What | Rule |
|---|---|
| The screen | 1000 × 750 fill the window, each way on its own, and meshes and letters are stretched with it |
| 1 in a script | After `set_fixed_point_multiplier`, 1 in a position is the width of the screen. So is 1 in a mesh |
| Size of letters | 20 high when `overlay_set_size` is 1, with lines of 18, or 21.6 with `tf_double_space`. Texts and buttons without a size have 1.2 |
| Where a letter stands | Where the one before it does, plus the `postshift` of that one and its own `preshift`. A space is 4 points wider than its number |
| Where a text begins | 5 to the right of its place, at any size. In the middle or at the right, its width counts those 5 as well. With a rim it begins 5 and 5 times the size to the right, and its width counts 5 and 20 times the size |
| How high it stands | The last line stands 1 and 5.4 times the size above the place, and more lines grow upwards |
| `tf_vertical_align_center` | Moves it down by 10.8 for each line and 0.5 more, at any size. So only letters of size 1 are in the middle |
| Ends of lines | At `^`, and at spaces alone. A line gets 895, or 5 less than the room that the text has. The space at the end needs room as well, and counts where the text is in the middle or at the right, but not with `tf_single_line`. A word that is too long goes on beyond it |
| Chinese | The translations of the game have a space behind every letter, on which distances and line ends rely. Chinese without spaces is never broken |
| Rims | The band around a letter in the picture of the font, in black. A font without a band, such as the Chinese one, gets dark edges |
| Buttons with a gold frame | Letters of 1.3, or smaller if they would be wider than 101 |
| Colours | Those of meshes count as light: what is seen is 0.97 of it to the power of 1/2.2. Those of texts are seen as they are. Halves are mixed as numbers of the screen |
| What covers what | The highest byte in the flags of a material is its order, and lower ones are drawn first. Within the same order, what was made later lies above. Texts lie above everything |
| Numbers of parts | From 0. Each `create_…` takes one, and nothing else does |
| In a container | Places count from its lower left corner, and everything ends at its edges. What is higher than it is seen from the top |
| `overlay_set_boundaries` | Takes fixed-point numbers. The values between them, and the limits in `create_slider_overlay`, are whole ones |
| Sliders | The handle goes 116 to either side of the place |
| Lists | The first thing that was added is the lowest line, and each line is 29.15 high |
| Main menu | Keeps 16 to 9, with black above and below, or on both sides |
| Menus | The text hangs from the top in a room of 650, and its middle is at 334. Choices are 40 apart. The first is at 235, or higher, so that the last is at 35 |
| Dialogs | A room of 605, with the middle at 647. The first answer is at 240, and each one 41 lower |
| Changes over time | `overlay_animate_…` goes at an even speed from the moment when it runs, and counts in milliseconds |
| `ti_on_presentation_run` | Once for each picture |
| Opening another screen | The script that says `start_presentation` runs to its end first, and then the first trigger of the new one |

- [ ] Not compared with the original yet: how the choices of a menu go down for a long text, how several screens lie over each other, which way a list opens, what follows on the last thing in a label with arrows, the colour of a plain button under the pointer, and how far the wheel scrolls.

<a id="operations"></a>
## Where each operation goes

On the left is an operation of the module system, and on the right the part that it makes or changes, and which property. The same names of properties work in `changes`.

<a id="operations-open"></a>
### Opening and closing

| Operation | Becomes |
|---|---|
| `start_presentation` | Opens a screen |
| `start_background_presentation` | Opens a screen behind a menu |
| `presentation_set_duration` | When it closes, in hundredths of a second |
| `is_presentation_active` | Whether a screen is open |

<a id="operations-create"></a>
### Making parts

| Operation | Becomes |
|---|---|
| `create_text_overlay` | `text` |
| `create_mesh_overlay` | `picture` |
| [ ] `create_mesh_overlay_with_item_id` | `view` of an item |
| `create_mesh_overlay_with_tableau_material` | `view` |
| `create_button_overlay` | `text` that can be pressed |
| `create_game_button_overlay` | Button in the style of the menus |
| `create_in_game_button_overlay` | Button in the style of battles |
| `create_image_button_overlay` | `picture` that can be pressed, with another one while it is down |
| `create_image_button_overlay_with_tableau_material` | `view` that can be pressed |
| `create_check_box_overlay` | Check box |
| `create_slider_overlay` | Slider |
| `create_progress_overlay` | Bar that fills |
| `create_number_box_overlay` | Box for a number, with arrows |
| `create_combo_button_overlay` | List that opens |
| `create_combo_label_overlay` | Box that is turned over with arrows |
| `create_listbox_overlay` | List |
| `create_text_box_overlay`, `create_simple_text_box_overlay` | Box to type into |
| `set_container_overlay` | Parts that are made next go into this `box` |
| `overlay_set_container_overlay` | Moves it to another `box`, which has to be made before it |

<a id="operations-change"></a>
### Changing parts

| Operation | Becomes |
|---|---|
| `overlay_set_position` | `at` |
| `overlay_get_position` | Reads `at` |
| `overlay_set_size` | `scale` |
| `overlay_set_area_size` | `size`, and what is beyond it scrolls |
| `overlay_set_mesh_rotation` | `turn`, for meshes alone |
| `overlay_set_additional_render_height` | What is drawn first |
| `overlay_set_material` | The material of a `picture` |
| `overlay_set_display` | `shown` |
| `overlay_set_color`, `overlay_set_alpha` | `color`, `alpha` |
| `overlay_set_hilight_color`, `overlay_set_hilight_alpha` | `color` and `alpha` while the pointer is over it |
| `overlay_animate_to_position`, `overlay_animate_to_size`, `overlay_animate_to_color`, `overlay_animate_to_alpha` | `at`, `scale`, `color`, `alpha`, over some time |
| `overlay_animate_to_highlight_color`, `overlay_animate_to_highlight_alpha` | `color` and `alpha` under the pointer, over some time |

<a id="operations-content"></a>
### Contents and input

| Operation | Becomes |
|---|---|
| `overlay_set_text` | The words of a `text` |
| `overlay_set_val` | `value` |
| `overlay_set_boundaries` | Least and most `value` |
| `overlay_add_item` | One more thing to choose |
| `overlay_set_tooltip` | `tooltip` |
| `set_tooltip_text` | Words next to the pointer |
| `overlay_obtain_focus` | Where typing goes |
| `mouse_get_position` | Where the pointer is |
| `show_object_details_overlay` | Whether names of things in a scene are shown |

<a id="operations-menu"></a>
### Menus and small scenes

| Operation | Becomes |
|---|---|
| `jump_to_menu` | Another menu |
| `set_background_mesh` | What is behind a menu |
| `set_game_menu_tableau_mesh` | `view` in a menu |
| `cur_tableau_…`, 17 of them | Put a camera, lights, meshes and people into a `view` |
| `cur_item_set_tableau_material` | What a coat of arms on a shield or on armour looks like |
| [ ] `cur_scene_prop_set_tableau_material`, `cur_map_icon_set_tableau_material`, `cur_agent_set_banner_tableau_material` | The same for things in a scene, on the map, and over the heads of people |

<a id="operations-wse2"></a>
### Those that WSE2 adds

| Operation | Becomes |
|---|---|
| `overlay_get_val` | Reads `value` |
| `overlay_enable` | `enabled`: with 0 it is grey and cannot be pressed |
| `overlay_button_set_type` | A button that stays down, and whether pressing it again brings it up |
| `overlay_get_scroll_pos`, `overlay_set_scroll_pos` | How far a `box` is scrolled, down or across |
| `overlay_item_set_text` | Other words for one of the things to choose |
| `str_store_overlay_text` | Reads the words of a `text` |
| `presentation_activate` | Which of several screens the next operations are about |
| `presentation_set_duration` with a second parameter | Closes the screen that it names |
| `start_conversation_presentation` | A screen over the window of a dialog |
| The flags `tf_scrollable_horizontal` and `tf_scrollable_horizontal_style_2` | A `box` that scrolls across |
| `menu_create_new`, `menu_add_item`, `menu_clear_items`, `menu_clear_generated` | Menus that are made while the game runs |
| [ ] `conversation_screen_auto_update_choice` | A dialog with a single choice goes on by itself |
| [ ] `set_show_use_tooltip` | The words at something that can be used |
| `show_hud` | Whether the screen of a battle is shown |
| [ ] `make_screenshot` | Saves a picture |
| The script `wse_window_opened` | Asks the module whether a presentation of its own replaces the inventory, the character or the party |
