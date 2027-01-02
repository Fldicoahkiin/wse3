# Visual packs

[README](../README.md) · [Picture](rendering.md) · [Surfaces](surfaces.md) · [Parameters](parameters.md) · **Visual packs** · [中文](zh-CN/visuals.md)

A visual pack is a folder that changes the whole picture: shadows, light, colours and the lens. It has a list of steps, some files of [WGSL](https://www.w3.org/TR/WGSL/) and a few presets. Without one, the picture is the same to the last bit as if there were no such thing.

- [Using a pack](#use)
- [Making one from scratch](#first)
- [The list of steps](#file)
- [When steps run](#places)
- [Images](#images)
- [Functions](#functions)
- [Values and presets](#values)
- [Lamps](#lamps)
- [Mistakes](#mistakes)
- [Limits and time](#limits)

<a id="use"></a>
## Using a pack

In the window, name its folder. The picture follows at once when you save one of its files:

```sh
cargo run --release --bin openwarband-window -- --game "C:/Games/MountBlade Warband" --scene scn_town_1_tavern --visuals examples/visuals/evening --preset hazy
```

Draw a single picture from the command line:

```sh
cargo run --release -- place scn_town_1_tavern --game "C:/Games/MountBlade Warband" --visuals examples/visuals/evening --preset hazy --out tavern.png
```

Without `--preset` it is the first one in the list. `--set visuals.evening.haze=0.5` changes a single value, and can be there many times.

<a id="look"></a>
### See what is going on

These work while the game runs, by the names of [parameters](parameters.md), for players, plugins and [AI](ai-tools.md#values):

| Parameter | What it does |
|---|---|
| `visuals.preset` | Which preset counts, by its place in the list, from 0 |
| `visuals.evening.on` | An effect on or off |
| `picture.shows` | One part of the picture alone, also without a pack: 1 how far away everything is, 2 where surfaces face, 3 how they move, 4 the light of lamps that cast shadows, 5 where the sun gets to, 6 how much light arrives from all around, 7 where lamps get to. 0 is the picture |

`look` with `visuals` tells an AI which effects there are, and how many milliseconds each part of the picture takes. On Direct3D 11, the time of a step that returns nothing counts for the step after it.

- [ ] A panel for this in the options

<a id="first"></a>
## Making one from scratch

[`examples/visuals/evening`](../examples/visuals/evening) makes the light warm and the corners dark. Copy that folder, or write it as follows.

`visuals.lua` says which images there are, and what happens first and what later:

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

`steps/evening.wgsl` has the function `warm`. It gets a pixel of the picture and returns the light there. `light_at` is the light up to this step, and a line with `//!` declares a value, as for [surfaces](surfaces.md#file):

```wgsl
//! corners = 0.35, 0 .. 1    how dark the corners get | 四角变暗多少

fn warm(p: Pixel) -> vec4f {
    let away = length(p.uv - 0.5) * 1.414;
    return vec4f(light_at(p.at) * vec3f(1.0, 0.93, 0.82) * (1.0 - corners * away * away), 1.0);
}
```

An effect can have several steps. In the example, `shrink` first makes the picture four times smaller, in an image `small` of its own, and `warm` reads that to spread the light.

<a id="file"></a>
## The list of steps

| In `visuals.lua` | What to write |
|---|---|
| `name`, `about` | The name, and a sentence about it. A text, or `{ en = "…", zh = "…" }` |
| `images` | [Images](#images) that steps hand on to each other, each with a name |
| `effects` | A list of effects, each with a file of WGSL |
| `off` | Which steps of the engine to leave out, such as `{ "flames" }` |
| `unlit` | Props whose fires [light nothing](#lamps), by their names in `scene_props.txt`, such as `{ "spr_candle_a" }` |
| `presets` | A list of [presets](#values). The first is the one to start with |

| In an effect | What to write |
|---|---|
| `file` | Its file, such as `"steps/fog.wgsl"`. The effect is called `fog` then |
| `title` | Its name for people |
| `on` | `false` if it is off at first |
| `steps` | The steps of this effect |

| In a step | What to write |
|---|---|
| `run` | Which function of the file |
| `before`, `after`, `instead` | Before, after or in place of which step of the engine. One of them |
| `writes` | The images that it writes, up to four of the same size |

Names of files have small letters, digits and `_`, and all of them lie in this folder.

<a id="places"></a>
## When steps run

For each picture the engine does this, in this order:

| Name | What it does | Can be replaced | Can be left out |
|---|---|---|---|
| `sun_maps` | Draws what the sun sees: once for the whole scene, or for each picture with [`shadows.everybody`](places.md#shadows) | | yes |
| `lamp_maps` | Draws what the lamps see | | yes |
| `surfaces` | Draws how far away each pixel is, where it faces and how it moves | | |
| `sun_light` | Looks at the maps to find out where the sun gets to | yes | |
| `lamp_light` | Looks at the maps to find out where each lamp gets to | yes | |
| `scene` | Draws everything solid in the light | | |
| `water` | Draws water | | yes |
| `glass` | Draws leaves, grass and other things that are not solid | | yes |
| `flames` | Draws fire, smoke and sparks | | yes |
| `smoothing` | Puts several pictures together, to take the steps from edges | yes | yes |
| `picture` | Exposure, glow and curve, which make the finished picture | yes | |

Steps come after `surfaces` at the earliest, and in place of `picture` at the latest. Several at the same place run in the order of the file. Menus and texts lie over all of this, and no pack can touch them.

A step in place of `smoothing` gets pictures that are moved by a part of a pixel, another one each time, whether the player has smoothing on or not. `view.shift` says by how much. Write what you put together into an image with `keeps` and into `color`, and find the place of a pixel in the picture before with `motion`.

A step in place of `picture` returns the finished picture, where 1 is as bright as the screen gets. Exposure, glow and curve are yours then. `view.exposure` is what the scene wants its light to be multiplied by.

<a id="images"></a>
## Images

Functions read them by their names, with `textureLoad(small, p.at, 0)` or `textureSampleLevel(small, smooth_sampler, p.uv, 0.0)`.

| Image of the engine | What it holds | Can be written |
|---|---|---|
| `depth` | Metres along the direction that the eye looks, `SKY` for the sky | |
| `normal` | Where the surface faces, read with `normal_at` | |
| `motion` | How far a point has moved since the picture before, in shares of width and height | |
| `color` | The picture up to this step, from `scene` on. `light_at` gives its light | yes |
| `open` | How much light arrives: red from the sun, green from all around, blue from all lamps | before `scene` |
| `lamps_first`, `lamps_second` | How much light of each lamp arrives: the first four, and the next | before `scene` |

`scene` multiplies the light with the shares in `open` and `lamps_…`, so every material has these shadows and none has to change.

Your own images stand in `images`:

```lua
images = {
	small = { format = "rgba16float", size = 1 / 4 },
	shade = { format = "r8unorm", empty = 1 },
}
```

| In an image | What to write |
|---|---|
| `format` | `r8unorm`, `rg8unorm`, `rgba8unorm`, `r16float`, `rg16float`, `rgba16float`, `r32float` or `rg11b10ufloat` |
| `size` | 1, `1 / 2`, `1 / 4` or `1 / 8` of the picture, or pixels such as `{ 64, 64 }`. 1 if left out |
| `levels` | How many levels it has, each half as large as the one before |
| `keeps` | With `true`, `small_before` has what it held in the picture before |
| `empty` | What steps read if no step has written it, such as when an effect is off |

<a id="functions"></a>
## Functions

A function that returns a `vec4f` fills an image like a picture. For several images it returns `Written(first, second)`. What it returns for `color` is light, and the engine converts it. A function that returns nothing writes by itself with `textureStore(small, p.at, …)`. This is the only way to write an image with levels, which are called `small_0`, `small_1` and so on.

| `Pixel` | |
|---|---|
| `at` | Column and row, counted from the top left corner |
| `uv` | Its place in the picture, from 0 to 1 |
| `size` | How large the image is that is being written |

| Function of the engine | What it gives |
|---|---|
| `depth_at(at)`, `normal_at(at)` | How far away a pixel is, and where it faces |
| `flat_at(at)` | Where it faces by the depth around it, without any rounding |
| `world_at(uv, away)` | The point of the world at a place in the picture |
| `seen_at(world)` | Where a point of the world is in the picture, and how far away |
| `light_at(at)` | The light up to this step |
| `sun_open(world, flat)` | How much of the sun arrives, from 0 to 1 |
| `lamp_open(n, world, flat)` | How much of lamp n arrives |
| `grain(at)` | Another number for each pixel, from 0 to 1, to set samples apart |
| `brightness(light)` | How bright it looks |
| `put(numbers, n, number)` | Replaces one of four numbers. Direct3D 11 cannot do `numbers[n] = …` in a loop |

`view` has the eye and the scene: `view.size`, `view.eye`, `view.right`, `view.up`, `view.forward`, `view.time`, `view.sun`, `view.sun_light`, `view.sky`, `view.fog`, and `view.room`, which is 1 in a room. All fields are in [`steps.wgsl`](../crates/visuals/src/steps.wgsl), and those of lamps in [`lamps.wgsl`](../crates/visuals/src/lamps.wgsl).

<a id="values"></a>
## Values and presets

A value from a `//!` line is called `effect.value`, such as `evening.haze`. One that is on or off starts with `yes` or `no`, and is a `bool` in the function. Every effect also has `evening.on`. If that is off, its steps do not run and take no time.

A preset is a file in the folder `presets`, with only what differs from the start:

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

`night`, `dawn`, `clouds`, `fog` and `room` are the values at night, in the morning and evening, under clouds, in fog and indoors. One passes into the other with the hour and the weather. `engine` changes [parameters of the engine](parameters.md#lamps). `scenes` has other values for some scenes.

All values are parameters of the engine too, with `visuals.` in front, and plugins, players and AI change them [in the same way](parameters.md): `visuals.evening.haze`, and `visuals.evening.haze@night` for the night.

<a id="lamps"></a>
## Lamps

`lamps.shadows` says how many lamps cast shadows, up to 8. Those come first whose light covers most of the picture, and shadows fade when one lamp takes the place of another. Each lamp has six maps. What stands still is drawn into them once, and what moves is added for each picture. Only what burns casts shadows: scenes also have lamps at the walls that brighten a room, without a fire next to them.

`lamps.fires` lets fires that have no lamp light what is around them. Their colour and strength come from their particles. `lamps.hidden` says how bright the lamps at the walls are. `lamps.brightest` limits how much light one lamp gives to a surface, so that wood and iron beside a fire do not turn white.

In a step, `lamps.count` is how many lamps have shadows, and `lamps.list[n]` has the `place`, `light` and `reach` of one. With `instead = "lamp_light"` you make the edges of the shadows yourself.

<a id="mistakes"></a>
## Mistakes

A message has the file, the line and a way out. A broken pack is not used, and the game goes on:

```text
steps/evening.wgsl:25: no definition in scope for identifier: `arround`: unknown identifier
visuals.lua:13: `color` is only there after `scene`
presets/hazy.lua: the pack has no value `evening.corner`
    Did you mean `evening.corners`?
```

<a id="limits"></a>
## Limits and time

A pack has at most 32 effects, 48 steps, 32 images and 32 presets. All images together take at most 1 GB with a picture of 3840 × 2160, where one with `keeps` counts twice, and one with levels a third more. A file of WGSL has at most 64 KB and 32 values, and one of Lua 1 MB. All loops of a step together take at most 20,000 steps for each pixel, and stop there. If all steps of a pack need more than 250 ms for a picture in the window, the pack is off until one of its files is saved.

With a pack the engine draws the depth first, which takes 0.3 ms in the tavern at 1920 × 1080. What is hidden takes no light then. These are the milliseconds for the shadows of lamps on a Radeon RX 6500 XT, for four lamps in the tavern with maps of 768 texels:

| | Vulkan | Direct3D 11 |
|---|---:|---:|
| Drawing all maps, only when something that stands still has changed | 2.6 | 2.8 |
| Each picture, with 40 people moving near the lamps | 0.7 | 0.7 |
| The engine's own look at the maps, as a part of `scene` | 1.3 | 1.2 |
