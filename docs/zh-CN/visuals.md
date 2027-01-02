# 画面包

[README](../../README.zh-CN.md) · [画面](rendering.md) · [表面](surfaces.md) · [参数](parameters.md) · **画面包** · [English](../visuals.md)

画面包是一个文件夹，装上以后改变整个画面：影子、光、颜色和镜头。里面是一张步骤表、几个 [WGSL](https://www.w3.org/TR/WGSL/) 文件和几套预设。不装的时候，画面和没有这个功能时逐像素相同。

- [用一个画面包](#use)
- [从零做一个](#first)
- [步骤表](#file)
- [什么时候运行](#places)
- [图](#images)
- [函数](#functions)
- [数值和预设](#values)
- [灯](#lamps)
- [写错的时候](#mistakes)
- [上限和用时](#limits)

<a id="use"></a>
## 用一个画面包

在窗口里用，写它的文件夹。保存其中的文件，画面马上跟着变：

```sh
cargo run --release --bin openwarband-window -- --game "C:/Games/MountBlade Warband" --scene scn_town_1_tavern --visuals examples/visuals/evening --preset hazy
```

用命令行画一张图：

```sh
cargo run --release -- place scn_town_1_tavern --game "C:/Games/MountBlade Warband" --visuals examples/visuals/evening --preset hazy --out tavern.png
```

不写 `--preset` 就用表里的第一套预设。`--set visuals.evening.haze=0.5` 单独改一个数值，可以写很多个。

<a id="look"></a>
### 看看画面里在做什么

游戏运行时就能改，用的是[参数](parameters.md)的名称，玩家、插件和 [AI](ai-tools.md#values) 都一样：

| 参数 | 做什么 |
|---|---|
| `visuals.preset` | 用第几套预设，从 0 数起 |
| `visuals.evening.on` | 开关一个效果 |
| `picture.shows` | 单独看画面的一样东西，没有画面包也能用：1 远近，2 表面朝哪边，3 怎样移动，4 能投影的灯照出的光，5 太阳照得到的地方，6 四周的光有多少照进来，7 灯照得到的地方。0 是画面 |

AI 用 `look` 看 `visuals`，能知道有哪些效果，画面的每一部分用多少毫秒。在 Direct3D 11 上，不返回东西的步骤，用时算在它后面那一步里。

- [ ] 选项里的面板

<a id="first"></a>
## 从零做一个

[`examples/visuals/evening`](../../examples/visuals/evening) 让光变暖、四角变暗。复制这个文件夹，或者照下面写。

`visuals.lua` 说有哪些图、先做什么后做什么：

```lua
return {
	name = { en = "Evening", zh = "傍晚" },
	effects = {
		{
			file = "steps/evening.wgsl",
			steps = {
				{ run = "warm", before = "picture", writes = { "color" } },
			},
		},
	},
}
```

`steps/evening.wgsl` 里是函数 `warm`。它收到画面上的一个像素，返回这里的光。`light_at` 是到这一步为止的光，`//!` 开头的一行登记一个数值，写法和[表面](surfaces.md#file)一样：

```wgsl
//! corners = 0.35, 0 .. 1    how dark the corners get | 四角变暗多少

fn warm(p: Pixel) -> vec4f {
    let away = length(p.uv - 0.5) * 1.414;
    return vec4f(light_at(p.at) * vec3f(1.0, 0.93, 0.82) * (1.0 - corners * away * away), 1.0);
}
```

一个效果可以有几步。例子里的 `shrink` 先把画面缩小到四分之一，写进自己的图 `small`，`warm` 再从里面读，让光散开。

<a id="file"></a>
## 步骤表

| `visuals.lua` 里 | 写什么 |
|---|---|
| `name`、`about` | 名称和一句介绍。写一段文字，或者 `{ en = "…", zh = "…" }` |
| `images` | 步骤之间传递的[图](#images)，每张有名称 |
| `effects` | 效果的列表，每个效果一个 WGSL 文件 |
| `off` | 引擎的哪些步骤不做，例如 `{ "flames" }` |
| `unlit` | 哪些物件的火不[照亮周围](#lamps)，写 `scene_props.txt` 里的名称，例如 `{ "spr_candle_a" }` |
| `presets` | [预设](#values)的列表，第一个是默认的 |

| 效果里 | 写什么 |
|---|---|
| `file` | 文件，例如 `"steps/fog.wgsl"`。效果就叫 `fog` |
| `title` | 给人看的名称 |
| `on` | `false` 表示开始时关着 |
| `steps` | 这个效果的步骤 |

| 步骤里 | 写什么 |
|---|---|
| `run` | 文件里的哪个函数 |
| `before`、`after`、`instead` | 在引擎的哪一步之前、之后，或者代替它。写其中一个 |
| `writes` | 写哪些图，最多四张，大小要一样 |

文件名用小写字母、数字和 `_`，都在这个文件夹里面。

<a id="places"></a>
## 什么时候运行

引擎每画一张，按这个次序做：

| 名称 | 做什么 | 能换掉 | 能关掉 |
|---|---|---|---|
| `sun_maps` | 画太阳的影子图：整个场景一张，只画一次；打开 [`shadows.everybody`](places.md#shadows) 时每张画面都画 | | 能 |
| `lamp_maps` | 画灯的影子图 | | 能 |
| `surfaces` | 画每个像素有多远、朝哪边、怎样移动 | | |
| `sun_light` | 查影子图，算太阳照不照得到 | 能 | |
| `lamp_light` | 查影子图，算每盏灯照不照得到 | 能 | |
| `scene` | 在光里画不透明的东西 | | |
| `water` | 画水 | | 能 |
| `glass` | 画树叶、草和别的半透明的东西 | | 能 |
| `flames` | 画火、烟和火花 | | 能 |
| `smoothing` | 把几张画面合起来，去掉边缘的锯齿 | 能 | 能 |
| `picture` | 曝光、光晕和色调，得到最后的画面 | 能 | |

步骤最早在 `surfaces` 之后，最晚代替 `picture`。同一个位置的几步，按它们在文件里的先后做。菜单和文字画在最上面，画面包碰不到。

代替 `smoothing` 的步骤，拿到的画面每张都挪了不到一个像素，每次挪的都不同，玩家有没有打开抗锯齿都一样。挪了多少在 `view.shift` 里。合好的画面写进一张带 `keeps` 的图，也写进 `color`；一个像素在上一张画面的哪里，用 `motion` 找。

代替 `picture` 的步骤返回最后的画面，1 是屏幕最亮。这时曝光、光晕和色调都由你做。场景想把光乘上多少，在 `view.exposure` 里。

<a id="images"></a>
## 图

在函数里直接用名称读它们，`textureLoad(small, p.at, 0)` 或 `textureSampleLevel(small, smooth_sampler, p.uv, 0.0)`。

| 引擎的图 | 内容 | 能写 |
|---|---|---|
| `depth` | 沿镜头方向有多少米远，天空是 `SKY` | |
| `normal` | 表面的朝向，用 `normal_at` 读 | |
| `motion` | 从上一张画面到这一张移动了多少，占画面宽和高的比例 | |
| `color` | 到这一步为止的画面，`scene` 之后才有。用 `light_at` 读出光 | 能 |
| `open` | 照得到多少光：红是太阳，绿是四面八方的光，蓝是全部的灯 | `scene` 之前 |
| `lamps_first`、`lamps_second` | 每盏灯照得到多少：前四盏和后四盏 | `scene` 之前 |

写进 `open` 和 `lamps_…` 的比例，`scene` 会乘到光上，所以每种材质都有影子，不用改材质。

自己的图写在 `images` 里：

```lua
images = {
	small = { format = "rgba16float", size = 1 / 4 },
	shade = { format = "r8unorm", empty = 1 },
}
```

| 图里 | 写什么 |
|---|---|
| `format` | `r8unorm`、`rg8unorm`、`rgba8unorm`、`r16float`、`rg16float`、`rgba16float`、`r32float` 或 `rg11b10ufloat` |
| `size` | 画面的 1、`1 / 2`、`1 / 4` 或 `1 / 8`，或者 `{ 64, 64 }` 这样的像素数。不写是 1 |
| `levels` | 有几级，每级是上一级的一半 |
| `keeps` | `true` 时，用 `small_before` 能读到上一张画面里的内容 |
| `empty` | 没有步骤写它的时候读到多少，例如效果关掉了 |

<a id="functions"></a>
## 函数

返回 `vec4f` 的函数像画一张图。写几张图时返回 `Written(第一张, 第二张)`。写 `color` 时返回的是光，引擎负责换算。不返回东西的函数用 `textureStore(small, p.at, …)` 自己写，有多级的图只能这样写，每级叫 `small_0`、`small_1`。

| `Pixel` | |
|---|---|
| `at` | 第几列第几行，从左上角数 |
| `uv` | 在画面上的位置，0 到 1 |
| `size` | 正在写的图有多大 |

| 引擎的函数 | 给出 |
|---|---|
| `depth_at(at)`、`normal_at(at)` | 一个像素有多远，和它朝哪边 |
| `flat_at(at)` | 由周围的远近算出的朝向，不带圆滑 |
| `world_at(uv, away)` | 画面上的一点在世界的哪里 |
| `seen_at(world)` | 世界里的一点在画面的哪里，和它有多远 |
| `light_at(at)` | 到这一步为止的光 |
| `sun_open(world, flat)` | 太阳照得到多少，0 到 1 |
| `lamp_open(n, world, flat)` | 第 n 盏灯照得到多少 |
| `grain(at)` | 每个像素不同的数，0 到 1，用来把取样错开 |
| `brightness(light)` | 看起来多亮 |
| `put(numbers, n, number)` | 换掉四个数里的一个。Direct3D 11 不能在循环里写 `numbers[n] = …` |

`view` 里有镜头和场景：`view.size`、`view.eye`、`view.right`、`view.up`、`view.forward`、`view.time`、`view.sun`、`view.sun_light`、`view.sky`、`view.fog`，`view.room` 在室内是 1。全部字段在 [`steps.wgsl`](../../crates/visuals/src/steps.wgsl)，灯的在 [`lamps.wgsl`](../../crates/visuals/src/lamps.wgsl)。

<a id="values"></a>
## 数值和预设

`//!` 登记的数值叫 `效果.数值`，例如 `evening.haze`。只有开和关的写 `yes` 或 `no`，函数里是 `bool`。每个效果都自带 `evening.on`，关掉时它的步骤不运行，也不花时间。

预设是 `presets` 文件夹里的一个文件，只写和开始值不同的：

```lua
return {
	name = { en = "Hazy", zh = "朦胧" },
	values = {
		["evening.haze"] = { 0.4, night = 0.6, room = 0.3 },
	},
	engine = { ["lamps.shadows"] = 4 },
	scenes = {
		scn_town_1_tavern = { ["evening.haze"] = 0.2 },
	},
}
```

`night`、`dawn`、`clouds`、`fog`、`room` 是夜里、清晨和傍晚、多云、有雾和室内的值，随时刻和天气平滑过渡。`engine` 改[引擎的参数](parameters.md#lamps)。`scenes` 是在某个场景里另用的值。

全部数值也是引擎的参数，名称前面加 `visuals.`，插件、玩家和 AI 都用[同样的写法](parameters.md)改：`visuals.evening.haze`，夜里的是 `visuals.evening.haze@night`。

<a id="lamps"></a>
## 灯

`lamps.shadows` 写几盏灯能投影，最多 8 盏。照亮画面最多的几盏优先，换灯时影子淡入淡出。每盏灯有六张影子图，不动的东西只画一次，会动的每张画面叠上去。只有在烧的灯投影：场景里还有些藏在墙边、用来把屋子照亮的灯，它们旁边没有火。

`lamps.fires` 让没有配灯的火照亮周围，颜色和强弱来自它的粒子。`lamps.hidden` 调藏起来的灯有多亮。`lamps.brightest` 限制一盏灯最多把表面照多亮，火边的木头和铁就不会照成一片白。

步骤里，`lamps.count` 是有影子的灯有几盏，`lamps.list[n]` 有它的 `place`、`light` 和 `reach`。用 `instead = "lamp_light"` 换成自己的影子边缘。

<a id="mistakes"></a>
## 写错的时候

消息里有文件、行号和改法。写坏的画面包不会用上，游戏照常：

```text
steps/evening.wgsl:25: no definition in scope for identifier: `arround`: unknown identifier
visuals.lua:13: `color` 在 `scene` 之后才有
presets/hazy.lua: 画面包里没有叫 `evening.corner` 的数值
    是不是想写 `evening.corners`？
```

<a id="limits"></a>
## 上限和用时

一个画面包最多 32 个效果、48 步、32 张图、32 套预设。全部的图加起来，在 3840 × 2160 的画面上不超过 1 GB；有 `keeps` 的算两份，有多级的多三分之一。一个 WGSL 文件最多 64 KB、32 个数值，Lua 文件最多 1 MB。一步里全部循环合起来，每个像素最多 20,000 步，到了就跳出。窗口里画一张时，全部步骤超过 250 毫秒，画面包就关掉，保存其中的文件后再试。

有画面包时，引擎先画一遍远近，在 1920 × 1080 上酒馆用 0.3 毫秒，之后被挡住的东西不再算光。下面是 Radeon RX 6500 XT 上灯的影子的用时，酒馆里四盏灯，影子图边长 768，单位是毫秒：

| | Vulkan | Direct3D 11 |
|---|---:|---:|
| 画全部影子图，只在不动的东西变了的时候 | 2.6 | 2.8 |
| 每张画面，灯旁边有 40 个人走动 | 0.7 | 0.7 |
| 引擎自己查影子图，算在 `scene` 里 | 1.3 | 1.2 |
