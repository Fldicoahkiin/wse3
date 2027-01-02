# 游戏里的场景

[README](../../README.zh-CN.md) · [设计](design.md) · **场景** · [来源](provenance.md) · [English](../places.md)

OpenWarband 用模组自己的文件搭出任何一个场景：室内或地面、物件、植物、灯、火焰、天气和光。`openwarband-assets` 读文件，`openwarband-terrain` 生成地面，`openwarband-stage` 把它们拼起来，游戏、编辑器和命令行都用它。

- [画一个场景](#draw-a-place)
- [文件里有什么](#what-the-files-hold)
- [地面](#ground)
- [什么挡路](#what-stops-people)
- [草](#grass)
- [细节级别](#levels-of-detail)
- [光和天气](#light)
- [影子](#shadows)
- [材质](#materials)
- [曝光和泛光](#exposure)
- [火焰和烟](#flames)
- [士兵](#soldiers)
- [加载](#loading)
- [和原版比较](#compared-with-the-original)
- [还在做的](#limits-today)

<a id="draw-a-place"></a>
## 画一个场景

```sh
openwarband place scn_village_1 --out village.png                       # 站在第一个入口点，正午
openwarband place scn_town_1_tavern --entry 1 --hour 22 --out tavern.png
openwarband place scn_village_1 --clouds 100 --haze 50 --out grey.png
openwarband place scn_village_1 --eye=164.7,244.8,11.8 --toward=0.88,0.47,0 --out village.png
openwarband place scn_village_1 --soldiers 1000 --soldiers-at 195,252 --out army.png
openwarband tour > places.json                        # 把模组的场景逐个加载一遍
```

回答是 JSON：

| 字段 | 内容 |
|---|---|
| `place` | 物件、植物、草丛、灯的数量，粒子有几处、画了几处，地形代码，还有哪些没有画 |
| `missing` | 场景要用而游戏里没有的东西，以及各要用几次 |
| `loaded` | 网格、三角形、贴图的数量，兆字节，毫秒，上传分成了几帧 |
| `passes`、`milliseconds` | 每个通道的调用数和三角形数，处理器和显卡的时间 |
| `culled` | 开 `occlusion_culling` 时：判断了多少实例，画了多少 |

`--print` 把场景写成 JSON。`--with 文件` 用自己的字段替换其中的内容，可以细到 `place`、`develop` 或 `effects` 里的单个字段。

<a id="what-the-files-hold"></a>
## 文件里有什么

| 文件 | 读取的内容 |
|---|---|
| `scenes.txt` | 名字，是不是室内，室内的网格，地形代码，水面高度，四周的山 |
| `SceneObj/*.sco`，版本 1 到 4 | 物件的位置、朝向、缩放和变体，地面上刷的涂层。士兵寻路用的网格跳过 |
| `scene_props.txt` | 网格、碰撞体、标记、初始化脚本 |
| `flora_kinds.txt` | 每种植物的网格、长在哪里、有多密 |
| `ground_specs.txt` | 每种地面的材质和颜色、下面露出的土、一张贴图铺多少米 |
| `skyboxes.txt` | 天空网格、太阳的方向和颜色、环境光、雾、画面效果的名字 |
| `postfx.txt` | 曝光、泛光，和几种光的系数 |
| `core_shaders.brf` | 材质写的着色器对应哪个 technique |
| `particle_systems.txt` | 火焰、火星和烟的网格、多少、寿命、速度、颜色和大小 |

东西按名字找，因为场景存盘之后各张表又改过。带 `sokf_invisible` 标记的物件不画，但会[挡路](#what-stops-people)。负的缩放是镜像。

灯、火焰和烟由物件的初始化脚本加上。这些脚本会运行算术、比较、条件块、物件的缩放、时刻、`set_current_color`、`set_position_delta`、`add_point_light` 和 `particle_system_add_new`，其他操作按编号列在 `notes` 里。

文件损坏，或者要的东西多得不合理时，会报错并写明是哪个文件：地面每边最多 512 个角、32 个涂层，刷的高度最多 1000 米，一个物件的脚本最多运行 1 万个操作。

<a id="ground"></a>
## 地面

场景的地面由 `scenes.txt` 里的地形代码算出来，步骤和随机数都和原版相同。场景文件里刷的内容再盖上去，从第一个角开始一个角对一个角，刷的那份是多大都行。回答里的 `ground` 写着用的代码。

代码是六个数，每个八位，最后八位是第一个：

| 数 | 内容 |
|---|---|
| 1 | 山丘和地面种类的随机数 |
| 2 | 河的随机数。最高一位为 1 时河深 2.3 米，否则 1.3 米 |
| 3 | 植物的随机数 |
| 4 | 沿 X 多少米（10 位）、沿 Y 多少米（10 位）。最高一位为 1 时有河 |
| 5 | 平地占百分之几（7 位）、山丘的高度（百分之几，7 位）、崎岖程度（7 位）、植物多密（百分之几，7 位）、地区，编号见 `header_terrain_types.py`（4 位） |
| 6 | 一格的边长减 2，单位米（2 位）、不长草（2 位） |

每边 40 到 250 格。`openwarband-terrain` 按这些步骤做：

| 步骤 | 做什么 |
|---|---|
| `kinds` | 按地区选石头、泥土、绿地和河床 |
| `valleys` | 选出山丘几乎不隆起的地方 |
| `edge` | 抬高最外面 13 排 |
| `hills`、`lower` | 加上圆的山丘，从宽到窄，再把最低的角放到 0 |
| `river` | 让一条河从一边流到另一边，压低两岸 |
| `smooth` | 每个角向周围的角靠拢 |
| `normals`、`shares` | 不太陡的地方铺泥土，泥土上一片片铺绿地，0 以下铺卵石 |
| `folds` | 选每一格沿哪条对角线折，让种类不同的那个角单独在一边 |
| `rough rock` | 光石头的角上下挪一点 |
| `squares` | 算出每一格上每种地面能看到多少 |
| `paint` | 加上场景文件里刷的高度和颜色 |
| `tint` | 让绿地有的地方更绿，有的地方稍微偏黄或偏紫 |
| `planes`、`last normals` | 几乎平的格子不折 |

用这些包写程序时，可以去掉一步、换掉一步或者加一步：

```rust
library.recipe.add(Some("river"), "crater", Arc::new(|ground, dice| {
    let deep = dice.between(2.0, 5.0);
    ground.corner_mut(60, 60).height -= deep;
}));
```

| 部分 | 来源 |
|---|---|
| 每种地面的贴图和法线贴图 | `ground_specs.txt` 和材质 |
| 泥土和草 | `ground_earth_under_grass` 这类材质的两张贴图，按草占的比例混合 |
| 一张贴图盖多大 | 40 米除以 `ground_specs.txt` 里的数，贴图的上边朝 +Y |
| 两种地面相接的地方 | 按画面上的数值混合，不按光混合 |

一个材质有一张底，上面最多盖三张。一格里更多时，最看不出来的几张不画。

- [ ] 用 Lua 写步骤。
- [ ] 名称里有 `random` 的场景，每次进去换一个代码。

**水面。** 地面低于 `scenes.txt` 里的水面高度时，整个场景铺一层水，一直到四周的山。`sf_muddy_water` 让水变黄。画面里看得到水时，倒影用一半的大小再画一遍场景。

- [ ] 人在水里走、游泳、溅起水花。

<a id="what-stops-people"></a>
## 什么挡路

大多数东西有两个形状：看得见的网格，和人与箭碰到的、更简单的碰撞体。表里写着哪个东西用哪个碰撞体，`solid::Solid` 把一个场景的碰撞体拼在一起：

| | 碰撞体 | 写在哪里 |
|---|---|---|
| 室内 | 每个房间一个 | `scenes.txt` |
| 物件 | 表里写了才有 | `scene_props.txt` |
| 植物 | 树、岩石和较大的灌木 | `flora_kinds.txt` |
| 地面 | 地面本身 | 地形代码 |

没有碰撞体的不挡路，例如地毯、食物、旗和草。只有编辑器里看得见的空气墙会挡路，四种 `spr_ai_limiter` 除外，它们是给游戏带领的士兵用的。楼梯的碰撞体是斜坡。球和胶囊换成十二边的三角形网格。

在生成的地面上，玩家走到离边缘 24 米处停下，按地形代码里的大小算，不管 `scenes.txt` 怎样写。室内按 `scenes.txt` 里的范围。

人需要的空间和原版一样：两面墙之间 60.5 厘米，横梁下面 1.635 米。能跨上 56.5 厘米，能走上 62.5 度的坡。

<a id="grass"></a>
## 草

树和灌木写在场景文件里。`flora_kinds.txt` 里标成草的不在，它们自己长在这个地区的绿地上，路、泥土和刷上去的草原上不长。表里标了一定会有的几种总是在，再由地形代码选三种，密度按表里写的。代码里写了不长草的场景没有，场景里的 `place.grass` 改变草有多少。

- [ ] 草丛长在和原版相同的位置。

<a id="levels-of-detail"></a>
## 细节级别

一个模型由网格 `name` 和名字后面接一个点、再接任意内容的所有网格组成，例如 `name.1` 和 `name.legs`，不论在哪个文件里。点后面是 `lod1` 到 `lod4` 的，例如 `name.lod1` 和 `name.lod1.legs`，是它的粗略版本。画哪一级，看模型的位置离镜头多远，和它的大小无关。画面是 1920 × 1080 时，各级从这个距离开始：

| 级别 | 0 | 1 | 2 | 3 | 4 |
|---|---:|---:|---:|---:|---:|
| 从多少米起 | 0 | 11.4 | 22.8 | 45.7 | 91.4 |

第 `n` 级从 `10 × 2^(n − 1) × √scale` 米开始，其中

```
scale = (0.75 + 0.5 × detail) × (width + height) / 2300 × 75 / view
```

`width` 和 `height` 是画面的宽和高，单位像素。`view` 是画面从下到上看到多少度，对话时 `75 / view` 按 2 算。`detail` 是参数 [`picture.character_detail`](parameters.md)，或者场景里的 `detail`。一个人穿的和拿的，都用他自己的位置算出的那一级。缺了某一级时，用更细的那一级代替。没有东西因为太小而不画。

大地图、tableau、展示人物和物品的窗口，以及没有 `place` 的场景，都用完整的模型。

<a id="light"></a>
## 光和天气

白色的表面正对强度为 1 的光，画面上就是 1。天空按时刻和云量从 `skyboxes.txt` 里选，表里有高动态范围的就用那一张。表里的数这样变成光，`t` 表示空气有多浑：

| | |
|---|---|
| 太阳 | 太阳的颜色 × (1 − t) ^ 1.5 |
| 环境光 | 环境光的颜色 + 0.2 × t × 雾的颜色 |
| 地面反上来的光 | 地面种类的颜色 × (环境光 + 0.33 × 太阳) |
| 有 `fog_distance` 时的 `t` | 180 / 米数，最大 1 |
| 有 `haze` 时的 `t` | 0.006 + 0.13 × (haze / 100)²，100 时是 1 |
| 室内 | 环境光 0.03，地面 0.02，没有太阳 |
| 灯 | `set_current_color` 的数 / 100，随距离（米）的平方减弱。红、绿、蓝每 1 照 10 米远 |

环境光、太阳和高光还要乘 `postfx.txt` 里各自的系数。

天气写在场景的 `place` 里：

```json
{"place": {"scene": "scn_village_1", "hour": 18, "clouds": 100, "haze": 25,
           "fog_distance": 400, "fog_color": [0.5, 0.5, 0.6], "lamps": 1}}
```

`clouds` 和 `haze` 从 0 到 100，和 `set_global_cloud_amount`、`set_global_haze_amount` 相同。`fog_distance` 是 `set_fog_distance` 的距离，在那个距离上光剩一半。雾、玻璃、烟和火焰和原版一样，按画面上的数值混合，不按光混合。

`air` 是 WSE2 的波浪、风和低处的雾那几个操作设的内容。不写时，场景和游戏里一样：

```json
{"place": {"air": {"toward": 0.5,
                   "waves": {"height": 1, "length": 16, "speed": 1},
                   "wind": {"strength": 0.3, "gust": 20, "speed": 4},
                   "low_fog": {"base": 12, "depth": 8, "more": 3}}}}
```

`toward` 是波浪和阵风去的方向，从 +X 向 +Y 转，单位弧度。`waves` 对应 `scene_set_water_waves`：波谷到波峰、波峰到波峰各多少米，速度是同样长度的真实波浪的几倍。`wind` 对应 `scene_set_flora_wind`：植物顶端最多移动多少米，两阵风相隔多少米，阵风每秒走多少米。`low_fog` 对应 `scene_set_height_fog`：高度 `base` 以下的雾在 `depth` 米里逐渐变浓，最后是上方的 1 + `more` 倍。

`sky` 是 `skyboxes.txt` 里的第几行，和 `set_skybox` 相同，写了就不按时刻选天空。`sun_light`、`ambient_light` 和 `ground_light` 是 `set_startup_sun_light` 那几个操作的光，各写三个数。

- [ ] 云的第三级。

<a id="shadows"></a>
## 影子

太阳投下的影子和原版一样。没有太阳就没有影子：室内、带 `sf_no_shadows` 的天空，以及霾使阳光弱于 0.1 的时候。

**场景**的影子是一张图，场景开始时画一次，之后不变。图里有地面、植物，以及场景文件里的物件和物品，都用完整的模型。下面这些不在里面：

- 人、马和投射物；
- 草和水；
- 带 `sokf_moveable`、`sokf_dynamic` 或 `sokf_dynamic_physics` 的物件，除非还带 `sokf_enforce_shadows`；
- 类型为 `sokf_type_ai_limiter`、`sokf_type_ai_limiter3d` 和 `sokf_type_player_limiter` 的物件。

脚本之后移动或拿走的东西，影子留在原地。

**人和马**在镜头附近有自己的影子，落在场景上，不落在别人身上。骑手算在坐骑的影子里。近处的影子是这个人的形状，远处换成一张影子片，用材质 `shadow_default` 的贴图，中间两种混合。画面是 1920 × 1080 时，5.7 米以内只有形状，18.8 米起只有影子片。场上超过 60 个单位，而且镜头 15 米以内超过 8 个时，两个距离都变近。玩家和玩家的坐骑始终是自己的形状。

只有离得最近的一些人有影子。程序自动调整这个距离，使有影子的人在 12 到 24 个之间，精细度高时更多。超过 200 米的人都没有影子。

| 参数 | 改变什么 |
|---|---|
| [`shadows.scene`](parameters.md)、`shadows.people` | 有没有影子 |
| `shadows.scene_size` | 场景的影子有多清晰 |
| `shadows.people_detail` | 离多近才有好的影子，也决定多少人有影子：最多约 24 人，高于 0.5 时 48 人，高于 0.75 时 64 人 |
| `shadows.people_rate` | 远处的影子多久重画一次 |
| `shadows.everybody` | 一切互相投影，和较新的游戏一样。开始时是关着的 |

插件放进场景的东西，影子和人的一样。

<a id="materials"></a>
## 材质

材质里写着着色器的名字，`core_shaders.brf` 说明它是游戏着色器文件里的哪个 technique。下面这些有对应的规则：

| Technique | 用在 | 特点 |
|---|---|---|
| `no_shading`、`simple_shading`、`notexture` | 招牌、旗、光斑 | 不受光 |
| `diffuse`、`diffuse_dynamic`、`skin_diffuse` | 简单的物件和粗的细节级别 | 贴图受太阳、天空和灯照 |
| `bumpmap` | 墙和房子 | 法线贴图的 x 在 alpha 里。灯只算照在这一件的位置上最亮的那盏 |
| `dot3`、`dot3_multitex` | 岩石和地面 | 平着看过去更亮 |
| `bumpmap_interior`、`bumpmap_interior_new` | 室内 | 只有灯和环境光 |
| `standart_…` | 盔甲、武器、动物、大多数物件 | 法线贴图，高光由 alpha 或单独的贴图决定，丝绸和皮毛的光泽，地面反上来的光 |
| `faceshader_…`、`face_shader…` | 脸 | 顶点的 alpha 混入老年的脸，光能绕到侧面 |
| `hair_shader`、`hair_shader_aniso` | 头发 | 沿发丝有两道高光 |
| `flora`、`grass` | 植物 | 各面一样亮，草画到 50 米 |
| `envmap_specular_diffuse` | 抛光的金属 | 映出周围的画面 |
| `soft_particle_add`、`soft_particle_modulate` | 火焰、烟 | 靠近表面时变淡 |
| `watermap`、`watermap_mud` | 河和海 | 映出场景，越平着看映得越多，浅的地方看得见底 |
| `watermap_for_objects` | 盆里的水 | 映出周围的画面 |

其他的按 `diffuse` 画，并列在 `missing` 里。

写程序时，在加载场景以前用同一个名字做一个 technique，就换掉了原来的规则：

```rust
let text = "fn technique(v: Varying) -> Lit {
    let texel = decoded(picture(v.uv).rgb) * v.color.rgb;
    let bright = select(0.4, 1.0, dot(normalize(v.normal), sun().at) > 0.3);
    return Lit(texel * bright, vec3f(0.0), 1.0);
}";
let api = renderer.adapter().api;
renderer.create_technique(TechniqueCode::new("dot3", &[techniques::COMMON, text], api, one_by_one)?);
```

`crates/stage/src/techniques` 里的 `common.wgsl` 有太阳、天空、灯、影子和法线贴图的函数，旁边的文件就是表里的那些规则。

- [ ] 用模组里的文件写 technique，以及模组自己的着色器文件。

<a id="exposure"></a>
## 曝光和泛光

天空那一行写着用 `postfx.txt` 里的哪一行，室内用 `pfx_indoors`。曝光跟着画面的平均亮度变，比阈值亮的部分散成泛光，再由四条曲线中的一条把光收进屏幕的范围。各个数的名字和 `module_postfx.py` 相同。场景可以写自己的一份：

```json
{"develop": {"curve": 0, "range": 128, "exposure": 0.5882, "mean": 0.9804, "most": 0.9804,
             "threshold": 0.0784, "power": 2.1176, "strength": 1.3725, "amount": 0.1255, "adapts": true}}
```

`"adapts": false` 让曝光保持不变，`"develop": null` 让光原样显示。

<a id="flames"></a>
## 火焰和烟

它们和别的[粒子](effects.md)一样。`particle_systems.txt` 写着有多少、活多久，颜色、大小和 alpha 怎样变。重力是 9.81 m/s² 的几分之几，负数往上升。阻尼是每秒的阻力。湍流是一定大小的涡，用多少 m/s² 推。

场景第一次画出来时，火已经烧了六秒。同样的运行每次看起来都一样，200 米以外不烧。

<a id="soldiers"></a>
## 士兵

场景里的 `army`，或者 `--soldiers`，在场景里放上模组的士兵。每个人从 `troops.txt` 里随机取一种有盔甲、靴子和武器的兵，按自己的编号[挑装备](script.md#gear)，动作和第一件武器相配。每次的随机结果都一样。没有人站在物件的包围盒里，也没有人站在超过 40 度的坡上。

<a id="loading"></a>
## 加载

处理器有多少线程，就用多少线程读文件、解码和检查。调用的线程按固定的次序上传，每帧 4 毫秒，用 `--upload` 可以改，中间照常画面。损坏的文件列在 `missing` 里，场景不用它继续加载。`TexturesHD` 里有同名的贴图时，用它代替 `Textures` 里的。

<a id="compared-with-the-original"></a>
## 和原版比较

形状、物件和树的位置、影子、天空和光都一致。不同的有：

| 场景 | 差别 |
|---|---|
| 室外 | 草和矮灌木、一片片更浓的绿色，位置不同 |
| `scn_town_1_arena` | 墙外少五棵树，它们的名字不在 `flora_kinds.txt` 里 |
| 室内 | 火焰的形状不同 |

原版自己声明了 19 个没有文件的场景，场景里还用到 19 件旧版本的物品和 12 种旧版本的植物。每个场景缺的都列在 `missing` 里。

<a id="limits-today"></a>
## 还在做的

- [ ] 本身是一件东西的粒子，例如葫芦的碎片。
- [ ] 物件会动，它们的脚本不只加灯和火焰。
- [ ] 不打开[灯的影子](visuals.md#lamps)时，灯光也不穿墙。灯的影子开始时是关着的。
- [ ] 草随风摆动。
- [ ] 士兵站到拱门下和院子里。
