# 界面

[README](../../README.zh-CN.md) · [路线图](roadmap.md) · [Lua 插件](script.md) · [表面](surfaces.md) · [AI 接口](ai.md) · **界面** · [English](../screens.md)

模组的 presentation、菜单和对话不用改就能用，样子和原版一样。背包、角色、战场血条这些原版写死的屏，也能改一处或者整屏换掉。

- [ ] 屏上的物品，以及小场景里的人挂在腰上和背上的武器，还没有画。
- [ ] 插件自己打开的屏和边玩边改还没有做，这里写的是做好以后的样子。

目录：

- [部件](#parts)
- [原版写死的屏](#original)
- [写一屏](#ways)
- [改别人的一屏](#changing)
- [文字](#text)
- [边玩边改](#editing)
- [限制](#limits)
- [原版的规则](#rules)
- [每一种操作落在哪里](#operations)

<a id="parts"></a>
## 部件

一屏由部件组成，部件里可以再放部件。基本的只有四种：

| 部件 | 画什么 | 用来做 |
|---|---|---|
| `box` | 自己不画。放下面的部件，可以裁掉超出的部分、滚动，按行、列或格子排 | 列表框、背包的格子 |
| `text` | 一段文字 | 标签、数字、输入框里的字 |
| `picture` | 游戏的网格、贴图、一块纯色，或作者写的[表面](surfaces.md) | 背景、按钮、血条 |
| `view` | 一个小场景：人物、物品、旗帜，有自己的镜头和灯 | 头像、背包里的人、纹章 |

任何部件都能按下、拖动、放下、输入和选择。按钮、滑块、勾选框和下拉框由这四种拼成，拼法写在 [controls.lua](../../crates/screens/original/controls.lua) 里。模组或插件的 `screens/controls.lua` 写了哪几种就换掉哪几种，每一屏和 presentation 里都换。

坐标和原版一样：屏幕宽 1000、高 750，原点在左下角。大小有两项，`scale` 是原来大小的几倍，`size` 是占多宽多高。自己写的屏可以改用左上角作原点，也可以选怎样适应别的宽高比：和原版一样拉满、保持比例，或贴着某一边。

键盘和手柄在能按的部件之间走，默认去那个方向上最近的一个，也可以写明去哪一个。

<a id="original"></a>
## 原版写死的屏

主菜单、存档、选项、菜单和对话都是引擎自带的文件：[main_menu.lua](../../crates/screens/original/main_menu.lua)、[load_game.lua](../../crates/screens/original/load_game.lua)、[options.lua](../../crates/screens/original/options.lua)、[menu.lua](../../crates/screens/original/menu.lua) 和 [talk.lua](../../crates/screens/original/talk.lua)。在模组或插件的 `screens/` 文件夹里放一个同名的文件，就换成你的，存盘以后马上看到。写错了，日志说明是哪一行，改好以前用回自带的。

菜单的全部内容就是这些：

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

要显示什么由引擎按名称给。同名的部件显示给的内容，不用文件里写的；`{名称}` 把它填进文字或数字里。模组 `game_variables.txt` 里的每一行也按名称给，所以在那里挪过主菜单的模组，这里也跟着挪。数字可以算：`"({game_menu_width} or 0.65) * 1000"` 在模组没有那一行时用 0.65。能用 `+ - * /`、括号和 `or`，名称也可以拼出来，例如 `{initial_{key}_button_position_x}`。框里的行也是给的，`each` 是一行的样子，里面的 `{text}` 是那一行的 `text`。

| 屏 | 给它什么 | 按下的名称 |
|---|---|---|
| `main_menu` | 引擎的版本 `version`；`plugins` 写明载入了哪些插件；`notice` 是玩之前要知道的事，例如上次没能进入游戏；`background` 是模组在 `meshes.txt` 里用 `main_menu_background` 登记的图 | `new_game`、`load_game`、`custom_battle`、`options`、`credits`、`quit` |
| `load_game` | `saves`，每行有 `title`、`day`、`time` 和文件名 `slot`；读不了时有原因 `trouble`；缺了存档时开着的插件时 `missing` 是 1，否则是 0 | `choose_save`、`restore`、`restore_all_the_same`、`delete_save`、`back` |
| `options` | 每个选项和每个[参数](parameters.md)现在的值，用它自己的名称；`keys`，每行有 `text`、`first`、`second` | `done` |
| `menu` | `said`、每行有 `text` 的 `choices`；模组设过的话，还有 `colour` 和 `background`；脚本放了 tableau 的话，还有 `tableau`、`value`、`x`、`y`、`size` | `choose` |
| `talk` | `speaker`、说话的兵种编号 `face`、`said`、每行有 `text` 的 `answers`；有回答时给一个空的 `hint` | `answer`、`go_on` |
| `map` | `date` 和 `time`；`doing`，玩家的队伍停着时在做什么；`heading` 和 `tilt`，镜头从正北往左转了多少度、向下看多少度 | `camp`、`reports`、`notes`、`inventory`、`character`、`party` |
| `character` | 人物的各项数值，写在文件开头 | `raise_attribute`、`raise_skill`、`raise_proficiency`、`reset`、`next_hero`、`previous_hero`、`done` |
| `inventory` | 两边各有什么、要付多少钱、鼠标指着的东西的说明，见[下文](#goods) | `bag`、`theirs`、`own_0` 到 `own_9`、`their_0` 到 `their_8`、`done` |
| `party` | 两边的成员和俘虏，选中的那一行的全部情况，见[下文](#goods) | `go_over`、`move_up`、`move_down`、`promote`、`talk_to`、`divisions`、`show_upgrades`、`reset`、`done` |
| `divisions` | 每行有 `text` 的 `divisions`；`division`，选中的兵种现在在哪个兵团。新名字在页面状态里叫 `name` | `classify`、`rename_class`、`close` |
| `notes` | 每行有 `text` 和 `key` 的 `keys`；选中的那条的 `title`、`text` 和它的 tableau | `note_before`、`note_after`、`turn_page`、`done` |
| `escape` | `off`，现在不能存档时是 `_` | `options`、`save`、`save_as`、`save_and_leave`、`leave`、`done` |
| `save_game` | 和 `load_game` 一样的 `saves`，多一个 `used`，总留一排空的 | `name_save`、`keep_save`、`drop_save`、`done` |
| `battle` | `health`、`horse_health`、`rides`、`shoots`、`ammo`、`has_shield`、`shield`、`crosshair`、`name`、`hint`。脚本的 `show_hud` 能让它不出现 | |
| `question` | `question_box` 的 `question`、`yes`、`no`，或者物品窗口关闭前问的那一句 | `say_yes`、`say_no` |
| `messages` | `messages`，每行有 `text`、`colour` 和过了几秒 `age` | |
| `loading` | `share`、`said`、`hint`、`hint_number`，以及 `background`：模组在 `meshes.txt` 里用 `loading_background` 登记的图 | |
| `performance` | [运行情况](script.md#performance)的各个数，名称写在 [performance.lua](../../crates/screens/original/performance.lua) 开头。它盖在别的上面，只有问要不要打开网址时不出现 | |

按下的名称在每一屏都管用，所以菜单里也能放一个 `quit` 按钮。没有人接的名称，按钮是关着的。

`load_game` 用页面状态里的 `chosen` 知道选了哪一个存档。存档放在模组现在用的[配置](plugins.md#setups)里，每个是一个文件，脚本的 `auto_save` 也存在那里。

- [ ] `tutorial` 和 `multiplayer` 还关着。
- [ ] 还不能捏脸，新人物用默认的脸。
- [ ] 笔记里的链接只是普通的字。
- [ ] 场景上面，所有弹药都画成一支箭；自己人头顶上还没有标记。
- [ ] 战场上按 Esc 会结束游戏。
- [ ] 选项里灰着的几行还没有接到引擎。按键只能看，还不能改。
- [ ] 载入游戏那一屏照 `game_variables.txt` 排，还没有和原版对照过。

文件开头可以写：

| | |
|---|---|
| `dark = true` | 后面看不到游戏的画面 |
| `shape = 16 / 9` | 保持这个比例，放在窗口中间。不写就和原版一样拉满 |
| `press = "go_on"` | 按在不是按钮的地方 |
| `start = { page = "battle" }` | 打开时的页面状态，名称自己取 |

部件可以写：

| 部件 | | |
|---|---|---|
| 全部 | `name`、`at`、`scale`、`alpha`、`tooltip` | `scale` 写一个数，或者横竖各一个 |
| | `colour` | `0xRRGGBB`，或者红、绿、蓝各 0 到 1。网格把它当作光 |
| | `follows` | 跟着鼠标走，`at` 从鼠标的位置算起 |
| | `when` | 页面状态是这样时才有，例如 `when = { page = "sound" }` |
| `picture` | `mesh`、`size` | 文件里网格的名称，或 `meshes.txt` 里的编号。写了 `size` 就拉成这么宽这么高，不管网格原来多大 |
| `text`、`button` | `text` | 文字，或者 `{ name = "ui_options", en = "Options", zh = "选项" }`：先找语言文件里这个名称的文字，没有就用这种语言的。写在后面的依次填进 `%d` 和 `%s`：`{ name = "ui_xp", en = "Experience: %d", "{experience}" }` |
| | `size`、`align` | 一行多宽，和 `left`、`center`、`right`。加上 `top` 从放的位置往下排，不加就往上长 |
| | `rim`、`single` | 描边。只排一行，多长都不换 |
| `text`、`box` | `frame` | 文字后面垫一块深色的底，四角有花纹，和人名后面的一样。文字多大它就多大；`follows` 时不会跑出屏幕 |
| `button` | `press` | 按下时的名称 |
| | `style` | 带边框的样式：`game`、`in_game`、`answer`、`tab`、`saved_game`；从放的位置往右画的 `short`、`medium`、`long`；还有 `page_tab`、`member`、`plus`、`slot`，自己没有图的格子 `worn`，和大地图那一条用的 `map` |
| | `drag` | 按下时马上报，松开的地方再报一次 |
| | `reads` | 按钮上没有字时，AI 读到的名称 |
| | `turn`、`on` | 按下后页面状态变成这样，是这样时按钮显得按住了。翻页不用写代码 |
| | `over`、`off` | 被指着时和关着时的颜色 |
| `slider`、`number` | `change`、`least`、`most` | 改的是哪个选项或参数，最小和最大。没有这个名称就是灰的 |
| `slider` | `step` | 相邻两个值差多少，不写是 1 |
| `check` | `change` | 开或关 |
| `input` | `write`、`most`、`secret`、`style` | 写字的框。写进去的字在页面状态里叫 `write` 写的名称。最多几个字；用星号代替；`style = "plate"` 是角色那屏的宽框 |
| `choice`、`list` | `change`、`items` | 从几项里选一项，用箭头翻或者打开来选。值是第几项，从 0 数。`items` 里写 `each = "sizes"` 时，页面收到的 `sizes` 每行再加一项，文字是那一行的 `text` |
| `view` | `size`、`person` | 多大，兵种编号。没有人就不出现 |
| | `from`、`toward`、`fov` | 镜头在哪里，朝哪边看，上下能看到多少度。人站在 `{ 0, 0, 0 }`，面朝 +Y，Z 向上，单位是米 |
| | `ambient`、`sun`、`shines` | 环境光和太阳的颜色，太阳往哪边照 |
| | `action`、`without` | 做什么动作（`actions.txt` 里的名称），不穿戴什么：`weapons`、`head`、`body`、`feet`、`hands`、`full_helmet` |
| | `tableau`、`value` | 不放人，改放一个 tableau：`tableau_materials.txt` 里的编号，和告诉它脚本的数 |
| | `item`、`modifier` | 不放人，改放一件物品：`item_kinds1.txt` 里的编号，和生锈、沉重之类的修饰。画得和框一样大，编号小于 0 就没有 |
| `box` | `each`、`lines`、`step` | 一行的样子，没有人给时用的行，隔多远一行。从上边往下排，放不下就从更高处开始，最后一行不出框。不写 `each` 时，框里的部件自己这样排 |
| | `flow`、`columns` | `"down"`；`"up"`，最后一行贴着框的底边；或者 `"grid"` 和一排几个，这时 `step` 写横竖两个数 |
| | `below` | 写在它前面的一段文字的名称。文字长到碰着这些行，行就往下让，让到框的底边为止 |
| | `size`、`scroll`、`bar` | 多大。写了 `scroll` 就裁掉超出的部分，可以滚动；`bar` 是滚动条宽几倍 |

<a id="goods"></a>
物品这一屏管五种窗口：自己的物品和丢弃处、战利品、买卖、场景里的箱子、同伴的装备。部队这一屏管八种：在大地图上或场景里遣散人、交换或交出成员、战斗后收留和扣押、雇佣兵、卖俘虏。现在是哪一种看 `kind`，编号和 `wse_window_opened` 里的一样。什么能放到哪里、要多少钱由引擎决定，所以你的页面画成什么样都不会破坏规则。

物品照自己的模型画，每种样子画一次：修饰、盾和衣服上的纹章、脚本在 `ti_on_init_item` 里换的网格和材质都算。玩家每做一件事，引擎就重新问一遍这些触发器，样子变了的重画。商人有一百件东西时，几帧之内全部画出来。

在场景里关掉物品窗口，玩家身上马上换成十个格子里的东西。这时双手是空的，战斗和竞技场里则拿着第一件武器和第一面盾。带 `mtf_synch_inventory` 的任务在打开窗口时，格子里是他现在剩下的：箭、盾还能挨多少、捡到的和丢掉的。场景结束后，他的全部物品恢复成进场前的样子，在窗口里做的改动也一样不算。从对话里打开某人的装备时，场景里这个兵种的人也一起换。

战役里有几样东西，场景结束后真的会少或变差：

- 带 `itp_remove_item_on_use` 的投掷武器，扔一件少一件。部队里的英雄要在一次任务里全部扔完才会失去，没扔完的会补满。
- 玩家进场时骑的马。在带 `mtf_battle_mode` 的任务里死在他胯下，五次里有一次从此变瘸。本来就瘸或凹背的，同样五次里有一次失去，条件是任务还带 `mtf_synch_inventory`。带 `itp_unique` 的马没事。

每次任务以后，玩家的箭、弩箭、盾和其他投掷武器都补满，子弹不补。其他人的全部补满。

`inventory` 得到的数据：

| | |
|---|---|
| `kind` | 0 自己的物品，1 战利品，2 买卖，3 箱子，4 同伴 |
| `bag`、`theirs` | 两边的格子，每格一行：`item`，空格是 -1；`modifier`、`name`、`is_empty` |
| `own_0` 到 `own_9`、`their_0` 到 `their_8` | 穿戴和手持的：四件武器、头、身体、脚、手、马、食物。后面加 `_modifier`、`_name`、`_is_empty` 是它的其他几项 |
| `carried`、`carried_modifier` | 鼠标上拿着的东西，没有是 -1 |
| `has_about`、`about` | 鼠标下面有没有东西，和说明它的各行，每行有 `text`、`scale` 和 `colour` |
| `name`、`money`、`person`、`armor` | 玩家的名字、钱、人像和护甲，`armor` 每行有 `text`。前面加 `their_` 是另一边的 |
| `owes` | 最后要付多少 |
| `trades`、`is_companion`、`has_food` | 是的话为 1。`has_food` 是有没有食物栏位 |

`party` 得到的数据：

| | |
|---|---|
| `kind` | 0 遣散，1 和 6 交换，2 卖俘虏，3 雇人，4 战斗以后，5 在场景里遣散，7 只交出 |
| `members`、`prisoners`、`theirs`、`their_prisoners` | 各行，有 `key`、`text`、`colour` |
| `size`、`room`、`prisoner_size`、`prisoner_room`、`party_morale`、`money`、`weekly_cost` | 部队的人数、上限、士气、钱和每周花费 |
| `has_other`、`their_name`、`their_prisoners_name` | 遣散时为 0，另一边的位置显示 `skills`；另一边两张表的标题 |
| `skills` | 遣散时显示的英雄最擅长的技能，每行有 `text`、`value`、`is_hero` |
| `person`、`person_name`、`wage`、`morale`、`note`、`class` | `key` 等于页面状态里 `chosen` 的那一行的情况 |
| `can_rise`、`ready`、`upgrades` | 能不能升级、有几个人能升，以及能升成什么，每行有 `text` 和 `cost` |
| `go_text` | `go_over` 按钮上的字 |
| `no_up`、`no_down`、`no_talk`、`no_go` | 现在不能按时是 `_`，接在名称后面 |
| `has_go`、`has_wage`、`has_morale`、`has_class`、`has_upgrades` | 有这一项要显示时为 1 |

写了 `drag` 的部件把自己的 `press` 报两次：按下时马上报一次，值是 1；松开时如果到了另一个上面，由那一个再报一次，值是 0。`follows` 的部件跟着鼠标走，用来显示手里拿着什么：

```lua
{ "box", name = "bag", at = { 690, 90 }, size = { 264, 560 }, scroll = true, flow = "grid", columns = 3, step = { 88, 88 },
	each = { "box",
		{ "button", style = "slot", scale = 0.88, press = "bag", drag = true, reads = "{name}" },
		{ "view", item = "{item}", modifier = "{modifier}", size = { 88, 88 } } } },
{ "view", item = "{carried}", modifier = "{carried_modifier}", size = { 176, 176 }, follows = true },
```

- [ ] 选项这一屏列出每个插件的设置和画面包的参数，从它们登记的自动生成：数字给滑块，几选一给左右翻的框。插件不用为设置写界面。

<a id="ways"></a>
## 写一屏

插件自己的屏也放在 `screens/` 里，做什么写在 `main.lua` 里。对话是这样：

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
dialog:set("said", "你来得正好。")
dialog:set("answers", { { text = "什么事？" }, { text = "告辞。" } })
dialog:on("answer", function(row) … end)
dialog:open()
```

代码按 `name` 找部件，给它内容。`each` 是一行的样子，给几行就排出几个，`{text}` 换成那一行里的 `text`。`press` 是按下时发出的事件，用 `on` 接住。

一屏打开时哪些键归它、哪些仍然归游戏，要不要暂停，能不能用 Esc 关掉，都写在这个文件的开头。

<a id="changing"></a>
## 改别人的一屏

模组或插件里放一个 `changes/<哪一屏>.lua`，只写改动。部件用名称指，presentation 里的部件没有名称，用创建的次序指：

```lua
-- changes/talk.lua
return {
	{ "said", scale = 1.2 },
	{ remove = "hint" },
	{ after = "answers", { "button", text = { zh = "稍后再说", en = "Later" }, press = "go_on" } },
}
```

`before` 把部件加在某一个的下面，`after` 加在它上面。

询问要不要在浏览器里打开网址的那一页只属于引擎。给它写文件不起作用，它也不用模组的任何东西；它开着时，别的都点不到。

先算模组的，再按次序算各个插件的。两个都改了同一项，用后一个的。在 `screens/` 里放了整屏的，前面各家的改动也一起换掉。

- [ ] 日志里写明是谁改了谁。
- [ ] presentation 里的部件也能改。

<a id="text"></a>
## 文字

- 文字写成 `{ zh = …, en = … }`，或者模组语言文件里的名称。
- 游戏的中文译文在每个汉字后面留一个空格，字距靠它。文件里的中文不用写，引擎会加。
- 原版的字体照 `font_data.xml` 和 `font.dds` 来。中文字体有 6,763 个汉字，每个 36 点，没有描边。
- 矢量字体从模组、插件或系统里取，任何大小都清楚，描边和阴影多粗都行。原版字体里没有的字也从这里补。
- 选项“清晰的文字”换成矢量字体来画，每个字占的位置照原版，所以排版不变。默认关。
- 自己写的屏按 Unicode 的规则换行：中文在字与字之间断，标点不放在行首。presentation 照原版的断法。
- 输入框能用系统的输入法打中文，正在拼的字显示在框里，候选窗口跟着光标。Windows、Linux 和 macOS 都一样。

<a id="editing"></a>
## 边玩边改

游戏运行时按一个键，点中部件，就能拖动、改大小、改字和颜色。改动写回文件里的那个数字，注释和排版都不动，和[试用别的数](effects.md#numbers)一样。

改 presentation 时，如果位置是脚本里写的常数，就改模组文件里的那个数，并给出模块系统的写法，可以贴回源码。如果是脚本算出来的，就写成一条 `changes`，并说明原因。

AI 用同样的命令，还能读到屏上每个部件的名称、文字、位置和能不能按。它按名称去按，不用猜坐标。

<a id="limits"></a>
## 限制

| | 最多 |
|---|---:|
| 一屏的部件 | 20,000 |
| 一个列表的选项 | 20,000 |
| 一段文字 | 1 MB |
| 一屏的文字加起来 | 4 MB |
| 同时开着的屏 | 64 |
| 脚本要求打开、还没有打开的窗口和 presentation。超过时丢掉最早的，脚本不会停 | 64 |

超过时脚本停下来，并说明原因。

<a id="rules"></a>
## 原版的规则

这些公开的说明里没有写，是从运行中的原版的画面上量出来的，中文和英文的字体各量过一轮，位置准到二十分之一个单位。长度的单位是千分之一个屏幕宽。

| 什么 | 规则 |
|---|---|
| 屏幕 | 1000 × 750 拉满窗口，横竖各拉各的，网格和文字跟着变形 |
| 脚本里的 1 | 除过 `set_fixed_point_multiplier` 设的倍数以后，位置里的 1 是屏幕的宽。网格的 1 也是 |
| 字的大小 | `overlay_set_size` 是 1 时，字高 20，每行 18，`tf_double_space` 时 21.6。没有设大小的文字和按钮是 1.2 |
| 一个字在哪里 | 上一个字的位置，加它的 `postshift`，再加自己的 `preshift`。空格比文件里的数宽 4 个点 |
| 一段字从哪里开始 | 放的位置往右 5，和大小无关。居中和右对齐时，宽度里也多算这 5。有描边时，起点往右 5 加 5 倍的大小，宽度多算 5 加 20 倍的大小 |
| 站在多高 | 最后一行的底线比放的位置高 1 加 5.4 倍的大小，更多的行往上长 |
| `tf_vertical_align_center` | 每行往下移 10.8，再移 0.5，和大小无关，所以只有大小是 1 的字真的居中 |
| 换行 | 在 `^` 处，其余只在空格处。没有自己的范围时一行最多 895，有范围时比范围窄 5。行末的空格也要占地方，居中和右对齐时算进宽度，`tf_single_line` 时不算。太长的词不断开，超出去 |
| 中文 | 游戏的译文在每个字后面都写了空格，字距和换行都靠它。没有空格的中文不会换行 |
| 描边 | 字体图里字外面那一圈，画成黑色。中文字体没有这一圈，字的边缘变暗 |
| 金边按钮 | 字的大小是 1.3，宽过 101 就缩小 |
| 颜色 | 网格的颜色当作光：显示出来的是 0.97 倍的 1/2.2 次方。文字的颜色照原样显示。半透明按显示的数值混合 |
| 谁盖住谁 | 材质的标志里最高一个字节是绘制次序，小的先画。次序相同的，后创建的在上面。文字在最上面 |
| 编号 | 从 0 开始，每个 `create_…` 用一个，别的都不占 |
| 放在容器里的 | 从容器的左下角算位置，到边缘就裁掉。比容器高时，先看到的是最上面 |
| `overlay_set_boundaries` | 上下限是定点数。滑条的值和 `create_slider_overlay` 里的上下限是整数 |
| 滑条 | 滑块从放的位置往两边各走 116 |
| 列表 | 先加的在最下面，每行高 29.15 |
| 主菜单 | 保持 16 比 9，多出来的上下或两边是黑的 |
| 菜单 | 文字从上往下，范围宽 650，以 334 为中心。选项隔 40，第一项在 235；选项多时往上挪，让最后一项在 35 |
| 对话 | 范围宽 605，以 647 为中心。第一句回答在 240，每句低 41 |
| 变化 | `overlay_animate_…` 匀速，从执行的那一刻算起，单位是毫秒 |
| `ti_on_presentation_run` | 每一帧一次 |
| 打开另一屏 | 执行 `start_presentation` 的脚本先跑完，新的一屏再跑它的第一个触发器 |

- [ ] 还没有和原版对照的：菜单文字很长时选项怎样往下让、几屏同时开着时的次序、下拉框往哪边打开、翻页框翻过最后一项以后到哪里、没有边框的按钮被指着时的颜色、滚轮一格滚多远。

<a id="operations"></a>
## 每一种操作落在哪里

左边是模块系统里的操作，右边是它创建或修改的部件和哪一项。名称相同的项，在 `changes` 里也能改。

<a id="operations-open"></a>
### 打开和关闭

| 操作 | 落成什么 |
|---|---|
| `start_presentation` | 打开一屏 |
| `start_background_presentation` | 打开菜单后面的一屏 |
| `presentation_set_duration` | 多久以后关，单位是百分之一秒 |
| `is_presentation_active` | 这一屏开着没有 |

<a id="operations-create"></a>
### 创建部件

| 操作 | 落成什么 |
|---|---|
| `create_text_overlay` | `text` |
| `create_mesh_overlay` | `picture` |
| [ ] `create_mesh_overlay_with_item_id` | `view`，放一件物品 |
| `create_mesh_overlay_with_tableau_material` | `view` |
| `create_button_overlay` | `text`，能按 |
| `create_game_button_overlay` | 按钮，用游戏菜单的样式 |
| `create_in_game_button_overlay` | 按钮，用战场上的样式 |
| `create_image_button_overlay` | `picture`，能按，按下换一张 |
| `create_image_button_overlay_with_tableau_material` | `view`，能按 |
| `create_check_box_overlay` | 勾选框 |
| `create_slider_overlay` | 滑块 |
| `create_progress_overlay` | 进度条 |
| `create_number_box_overlay` | 带箭头的数字框 |
| `create_combo_button_overlay` | 下拉框 |
| `create_combo_label_overlay` | 左右翻的框 |
| `create_listbox_overlay` | 列表框 |
| `create_text_box_overlay`、`create_simple_text_box_overlay` | 输入框 |
| `set_container_overlay` | 后面创建的部件放进这个 `box` |
| `overlay_set_container_overlay` | 换到另一个 `box`，要比它先创建 |

<a id="operations-change"></a>
### 修改部件

| 操作 | 落成什么 |
|---|---|
| `overlay_set_position` | `at` |
| `overlay_get_position` | 读 `at` |
| `overlay_set_size` | `scale` |
| `overlay_set_area_size` | `size`，超出的能滚动 |
| `overlay_set_mesh_rotation` | `turn`，只对网格 |
| `overlay_set_additional_render_height` | 画的先后 |
| `overlay_set_material` | `picture` 的材质 |
| `overlay_set_display` | `shown` |
| `overlay_set_color`、`overlay_set_alpha` | `color`、`alpha` |
| `overlay_set_hilight_color`、`overlay_set_hilight_alpha` | 鼠标指着时的 `color` 和 `alpha` |
| `overlay_animate_to_position`、`overlay_animate_to_size`、`overlay_animate_to_color`、`overlay_animate_to_alpha` | `at`、`scale`、`color`、`alpha`，在一段时间里变过去 |
| `overlay_animate_to_highlight_color`、`overlay_animate_to_highlight_alpha` | 鼠标指着时的 `color` 和 `alpha`，在一段时间里变过去 |

<a id="operations-content"></a>
### 内容和输入

| 操作 | 落成什么 |
|---|---|
| `overlay_set_text` | `text` 的文字 |
| `overlay_set_val` | `value` |
| `overlay_set_boundaries` | `value` 的范围 |
| `overlay_add_item` | 加一个选项 |
| `overlay_set_tooltip` | `tooltip` |
| `set_tooltip_text` | 鼠标旁的提示 |
| `overlay_obtain_focus` | 输入焦点 |
| `mouse_get_position` | 鼠标在哪里 |
| `show_object_details_overlay` | 场景里物品的名称显示不显示 |

<a id="operations-menu"></a>
### 菜单和小场景

| 操作 | 落成什么 |
|---|---|
| `jump_to_menu` | 换一个菜单 |
| `set_background_mesh` | 菜单的背景 |
| `set_game_menu_tableau_mesh` | 菜单里的 `view` |
| `cur_tableau_…`，17 种 | 把镜头、灯、网格和人放进 `view` |
| `cur_item_set_tableau_material` | 盾和盔甲上的纹章是什么样 |
| [ ] `cur_scene_prop_set_tableau_material`、`cur_map_icon_set_tableau_material`、`cur_agent_set_banner_tableau_material` | 场景里的东西、大地图上的图标和人头顶上的旗，同样处理 |

<a id="operations-wse2"></a>
### WSE2 加的

| 操作 | 落成什么 |
|---|---|
| `overlay_get_val` | 读 `value` |
| `overlay_enable` | `enabled`：写 0 就灰掉，不能按 |
| `overlay_button_set_type` | 按钮按下以后停在按下的样子，再按一次能不能弹起来 |
| `overlay_get_scroll_pos`、`overlay_set_scroll_pos` | `box` 滚到哪里，竖向或横向 |
| `overlay_item_set_text` | 改一个选项的文字 |
| `str_store_overlay_text` | 读 `text` 的文字 |
| `presentation_activate` | 几屏叠着时，后面的操作改这一屏 |
| `presentation_set_duration`，带第二个参数 | 关掉指定的一屏 |
| `start_conversation_presentation` | 叠在对话窗口上的一屏 |
| 标志 `tf_scrollable_horizontal`、`tf_scrollable_horizontal_style_2` | `box` 能横向滚动 |
| `menu_create_new`、`menu_add_item`、`menu_clear_items`、`menu_clear_generated` | 运行时造出来的菜单 |
| [ ] `conversation_screen_auto_update_choice` | 对话只有一个选项时自动往下走 |
| [ ] `set_show_use_tooltip` | 指着能用的东西时的提示 |
| `show_hud` | 战场上那一屏显示不显示 |
| [ ] `make_screenshot` | 存一张画面 |
| 脚本 `wse_window_opened` | 打开背包、角色、部队时问模组要不要换成它自己的 presentation |
