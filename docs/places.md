# Places of the game

[README](../README.md) · [Design](design.md) · **Places** · [Provenance](provenance.md) · [简体中文](zh-CN/places.md)

OpenWarband puts up any scene of a module from its own files: the room or the ground, props, plants, lamps, flames, weather and light. `openwarband-assets` reads the files, `openwarband-terrain` makes the ground, and `openwarband-stage` puts everything together for the game, the editor and the command line.

- [Draw a place](#draw-a-place)
- [What the files hold](#what-the-files-hold)
- [Ground](#ground)
- [What stops people](#what-stops-people)
- [Grass](#grass)
- [Levels of detail](#levels-of-detail)
- [Light and weather](#light)
- [Shadows](#shadows)
- [Materials](#materials)
- [Exposure and glow](#exposure)
- [Flames and smoke](#flames)
- [Soldiers](#soldiers)
- [Loading](#loading)
- [Compared with the original](#compared-with-the-original)
- [What is still being built](#limits-today)

<a id="draw-a-place"></a>
## Draw a place

```sh
openwarband place scn_village_1 --out village.png                       # from the first entry point, at noon
openwarband place scn_town_1_tavern --entry 1 --hour 22 --out tavern.png
openwarband place scn_village_1 --clouds 100 --haze 50 --out grey.png
openwarband place scn_village_1 --eye=164.7,244.8,11.8 --toward=0.88,0.47,0 --out village.png
openwarband place scn_village_1 --soldiers 1000 --soldiers-at 195,252 --out army.png
openwarband tour > places.json                        # every place of the module, one by one
```

The answer is JSON:

| Field | Contents |
|---|---|
| `place` | Props, plants, tufts of grass, lights, particle systems and how many of them are drawn, the terrain code, and notes on what was left out |
| `missing` | What the scene asks for and the game does not have, with how often |
| `loaded` | Meshes, triangles, textures, megabytes, milliseconds, frames that the uploads took |
| `passes`, `milliseconds` | Calls and triangles of each pass, time on the processor and on the graphics card |
| `culled` | With `occlusion_culling`: instances that were tested, and those that were drawn |

`--print` writes the scene as JSON, and `--with FILE` puts fields of your own over it, down to single fields of `place`, `develop` or `effects`.

<a id="what-the-files-hold"></a>
## What the files hold

| File | What is read |
|---|---|
| `scenes.txt` | Name, whether it is a room, mesh of the room, terrain code, height of the water, mesh of the hills around it |
| `SceneObj/*.sco`, versions 1 to 4 | Objects with place, axes, scale and variation; what was painted on the ground. The mesh for soldiers' paths is skipped |
| `scene_props.txt` | Mesh, collision body, flags, start-up script |
| `flora_kinds.txt` | Meshes of each plant, where it grows, how densely |
| `ground_specs.txt` | Material and colour of each kind of ground, the bare ground under it, metres that a texture covers |
| `skyboxes.txt` | Sky mesh, direction and colour of the sun, ambient light, fog, name of the effect on the picture |
| `postfx.txt` | Exposure, glow, and factors of the light |
| `core_shaders.brf` | The technique behind the shader that a material names |
| `particle_systems.txt` | Mesh, rate, life, speed, colours and sizes of flames, sparks and smoke |

Things are found by their names, because tables have changed since the scenes were saved. Props marked `sokf_invisible` are not drawn, and still [stop people](#what-stops-people). Negative scales mirror a prop.

Lamps, flames and smoke belong to props whose start-up script adds them. Those scripts run with arithmetic, comparisons, blocks, the scale of the prop, the time of day, `set_current_color`, `set_position_delta`, `add_point_light` and `particle_system_add_new`. Any other operation is listed in `notes` with its number.

A damaged file, or one that asks for more than there can be, is an error that names it: a ground has at most 512 corners along an edge and 32 layers, painted heights go up to 1000 m, and the scripts of one prop run at most 10,000 operations.

<a id="ground"></a>
## Ground

The ground of a scene comes from its terrain code in `scenes.txt`, by the steps and with the random numbers of the original. What was painted in the scene file is laid over it, corner on corner from the first one, whatever size the paint has. `ground` in the answer has the code.

The code is six numbers of eight digits each, with the last one first:

| Number | Contents |
|---|---|
| 1 | Random numbers of hills and kinds of ground |
| 2 | Random numbers of the river; the highest bit makes it 2.3 m deep and not 1.3 |
| 3 | Random numbers of plants |
| 4 | Metres along X (10 bits) and Y (10 bits); the highest bit makes a river |
| 5 | Level ground in per cent (7 bits), height of hills in per cent (7), how rugged (7), plants in per cent (7), the region by `header_terrain_types.py` (4) |
| 6 | Metres along the side of a square, less 2 (2 bits), no grass (2) |

A ground has 40 to 250 squares along each side. `openwarband-terrain` makes it in these steps:

| Step | What it does |
|---|---|
| `kinds` | Chooses stone, earth, green ground and river bed by the region |
| `valleys` | Chooses where hills hardly rise |
| `edge` | Raises the 13 outer rows |
| `hills`, `lower` | Adds round hills, from wide to narrow, and puts the lowest corner at 0 |
| `river` | Lets a river flow from one edge to another, and lowers its banks |
| `smooth` | Moves each corner towards its neighbours |
| `normals`, `shares` | Lays earth where it is not too steep, green ground on earth in patches, pebbles below 0 |
| `folds` | Folds each square so that a corner with another kind of ground stands alone |
| `rough rock` | Moves corners of bare rock up or down |
| `squares` | Works out how much is seen of each kind on each square |
| `paint` | Adds the heights and colours of the scene file |
| `tint` | Makes some places of green country greener, others a little yellow or violet |
| `planes`, `last normals` | Unfolds squares that are almost level |

A program that uses the packages can leave out steps, replace them, or add some:

```rust
library.recipe.add(Some("river"), "crater", Arc::new(|ground, dice| {
    let deep = dice.between(2.0, 5.0);
    ground.corner_mut(60, 60).height -= deep;
}));
```

| Part | Source |
|---|---|
| Texture and normal map of each kind | `ground_specs.txt` and the material |
| Earth and grass | Both textures of a material such as `ground_earth_under_grass`, mixed by the share of grass |
| Size of a texture | 40 metres divided by the number in `ground_specs.txt`, with its top towards +Y |
| Where kinds meet | Mixed as numbers of the picture, not as light |

A material shows one texture and up to three over it. Where a square has more, those that are seen least are left out.

- [ ] Steps in Lua.
- [ ] Scenes with `random` in their names get another code each time that somebody enters.

**Water.** Where the ground goes below the height of the water in `scenes.txt`, level water lies over the whole scene, as far as the hills around it. `sf_muddy_water` makes it brown. The scene is drawn a second time for its mirror, at half the size, when water is in the view.

- [ ] People wade, swim and splash.

<a id="what-stops-people"></a>
## What stops people

Most things have two shapes: the mesh that is seen, and a simpler collision body that people and arrows meet. The tables say which body belongs to what, and `solid::Solid` puts them together for a place:

| | Body | Where it is named |
|---|---|---|
| The room | One for each room | `scenes.txt` |
| Props | Those that have one | `scene_props.txt` |
| Plants | Trees, rocks and larger bushes | `flora_kinds.txt` |
| Ground | The ground itself | Its terrain code |

What has no body stops nobody, such as carpets, food, flags and grass. Barriers that only the editor shows do, except for the four `spr_ai_limiter`, which are for soldiers whom the game leads. The bodies of stairs are slopes. Balls and capsules become triangles with twelve sides.

The player is stopped 24 metres before the edge of a generated ground, counted from the size in its code, whatever `scenes.txt` says. In rooms the limits of `scenes.txt` hold.

People need as much room as in the original: a gap of 60.5 cm between two walls and 1.635 m under a beam. They get over 56.5 cm and up slopes of 62.5 degrees.

<a id="grass"></a>
## Grass

Trees and bushes are in the scene file. Kinds that `flora_kinds.txt` calls grass are not: they grow by themselves on the green ground of the region, and not on paths, earth or painted steppe. The kinds that the table guarantees are always there, with three others that the terrain code chooses, as densely as the table says. `bare` in the code leaves them out, and `place.grass` in a scene changes how much there is.

- [ ] Tufts stand where they do in the original.

<a id="levels-of-detail"></a>
## Levels of detail

A model is the mesh `name` together with all meshes that have a dot and anything else behind this name, such as `name.1` and `name.legs`, whichever files they are in. Those with `.lod1` to `.lod4` there, such as `name.lod1` and `name.lod1.legs`, are its coarser versions. Which one is drawn depends on how far the place of the model is from the camera, and not on how large it is. These are the distances in a picture of 1920 × 1080:

| Level | 0 | 1 | 2 | 3 | 4 |
|---|---:|---:|---:|---:|---:|
| From, in metres | 0 | 11.4 | 22.8 | 45.7 | 91.4 |

Level `n` begins at `10 × 2^(n − 1) × √scale` metres, with

```
scale = (0.75 + 0.5 × detail) × (width + height) / 2300 × 75 / view
```

`width` and `height` are those of the picture in pixels, and `view` is how many degrees it shows from below to above. In a talk, `75 / view` counts as 2. `detail` is the parameter [`picture.character_detail`](parameters.md), or the field `detail` of a scene. Everything that somebody wears and holds has the level that his own place gives him. A level that does not exist leaves its share to the next finer one. Nothing is left out because it is small.

The campaign map, tableaus, the windows for people and things, and scenes without a `place` show everything in full.

<a id="light"></a>
## Light and weather

A white surface that faces a light of 1 shows 1. The sky for the hour and the clouds is taken from `skyboxes.txt`, with a high range if the table has one. Its numbers become light like this, where `t` is how thick the air is:

| | |
|---|---|
| Sun | Its colour × (1 − t) ^ 1.5 |
| Ambient light | Its colour + 0.2 × t × the colour of the fog |
| Light from the ground | The colour of the kind of ground × (ambient light + 0.33 × sun) |
| `t` with `fog_distance` | 180 / metres, and at most 1 |
| `t` with `haze` | 0.006 + 0.13 × (haze / 100)², and 1 for 100 |
| Rooms | Ambient light 0.03, from the ground 0.02, no sun |
| Lamps | The numbers of `set_current_color` / 100, by the square of the distance in metres. They reach 10 m for each whole of red, green and blue |

The factors of `postfx.txt` for ambient light, sun and highlights come on top.

`place` in a scene has the weather:

```json
{"place": {"scene": "scn_village_1", "hour": 18, "clouds": 100, "haze": 25,
           "fog_distance": 400, "fog_color": [0.5, 0.5, 0.6], "lamps": 1}}
```

`clouds` and `haze` go from 0 to 100, as `set_global_cloud_amount` and `set_global_haze_amount` have them. `fog_distance` is that of `set_fog_distance`, and half of the light is left at that distance. Fog, glass, smoke and flames are mixed as numbers of the picture and not as light, as in the original.

`air` has what the operations of WSE2 for waves, wind and low fog set. Without it, the scene is as in the game:

```json
{"place": {"air": {"toward": 0.5,
                   "waves": {"height": 1, "length": 16, "speed": 1},
                   "wind": {"strength": 0.3, "gust": 20, "speed": 4},
                   "low_fog": {"base": 12, "depth": 8, "more": 3}}}}
```

`toward` is where waves and gusts go, in radians from +X towards +Y. `waves` are those of `scene_set_water_waves`: metres from trough to crest and from crest to crest, and the speed compared with waves of that length in the world. `wind` is that of `scene_set_flora_wind`: metres by which the tip of a plant moves, metres from one gust to the next, and metres that a gust goes in a second. `low_fog` is that of `scene_set_height_fog`: below the height `base` the fog gets thicker over `depth` metres, until it is 1 + `more` times as thick as above.

`sky` is a row of `skyboxes.txt`, as `set_skybox` has it, and takes the place of the sky of the hour. `sun_light`, `ambient_light` and `ground_light` are the lights of `set_startup_sun_light` and its like, each as three numbers.

- [ ] The third degree of clouds.

<a id="shadows"></a>
## Shadows

The sun throws shadows as in the original. Without a sun there are none: in rooms, under a sky with `sf_no_shadows`, and when haze leaves less than 0.1 of the sun.

**The scene** has one picture of its shadows, which is drawn when it begins and then stays. In it are the ground, plants, props and items of the scene file, all in full detail. Left out are

- people, horses and missiles,
- grass and water,
- props with `sokf_moveable`, `sokf_dynamic` or `sokf_dynamic_physics`, unless they have `sokf_enforce_shadows`,
- props of the types `sokf_type_ai_limiter`, `sokf_type_ai_limiter3d` and `sokf_type_player_limiter`.

What a script moves or takes away later leaves its shadow behind.

**People and horses** near the camera have shadows of their own, which fall on the scene and not on other people. A rider is part of the shadow of his horse. Near the camera it has his shape, farther away it is a sheet with the texture of the material `shadow_default`, and in between both are mixed. In a picture of 1920 × 1080 the shape is all there is up to 5.7 metres, and the sheet from 18.8 metres on. With more than 60 units on the field and more than 8 of them within 15 metres of the camera, both come nearer. The player and his horse always have their shape.

Only the nearest have one. The distance adjusts itself, so that there are 12 to 24 of them, and with more detail more. Nobody farther away than 200 metres has one.

| Parameter | What it changes |
|---|---|
| [`shadows.scene`](parameters.md), `shadows.people` | Whether there are any |
| `shadows.scene_size` | How sharp those of the scene are |
| `shadows.people_detail` | How near somebody has to be for a good shadow, and how many have one: up to 24, above 0.5 up to 48, and above 0.75 up to 64 |
| `shadows.people_rate` | How often those far away are drawn anew |
| `shadows.everybody` | Everything throws shadows on everything, as in newer games. Off at first |

What plugins put into a scene has the same shadows as people.

<a id="materials"></a>
## Materials

A material names a shader, and `core_shaders.brf` says which technique of the game's shader file that is. These have a rule here:

| Techniques | For | What is special |
|---|---|---|
| `no_shading`, `simple_shading`, `notexture` | Signs, banners, light spots | No light |
| `diffuse`, `diffuse_dynamic`, `skin_diffuse` | Simple props and coarse levels | Sun, sky and lamps on a texture |
| `bumpmap` | Walls and houses | A normal map with x in alpha. Of all lamps, only the brightest one at the place of the piece |
| `dot3`, `dot3_multitex` | Rock and ground | Brighter for who looks along it |
| `bumpmap_interior`, `bumpmap_interior_new` | Rooms | Lamps and ambient light alone |
| `standart_…` | Armour, weapons, animals, most props | Normal map, highlight from alpha or from a map of its own, sheen of silk and coats, light from the ground |
| `faceshader_…`, `face_shader…` | Faces | Alpha of the corners mixes in the old face. Light reaches around |
| `hair_shader`, `hair_shader_aniso` | Hair | Two highlights along the strands |
| `flora`, `grass` | Plants | As bright on every side. Grass ends at 50 m |
| `envmap_specular_diffuse` | Polished metal | Shows a picture of its surroundings |
| `soft_particle_add`, `soft_particle_modulate` | Flames, smoke | Fade in front of a surface |
| `watermap`, `watermap_mud` | Rivers and the sea | The scene in its mirror, more of it the flatter one looks. Clear where it is shallow |
| `watermap_for_objects` | Water in tubs | A picture of the surroundings |

Anything else is drawn like `diffuse` and listed in `missing`.

A program puts its own rule in the place of one of them by making a technique with that name before the place is loaded:

```rust
let text = "fn technique(v: Varying) -> Lit {
    let texel = decoded(picture(v.uv).rgb) * v.color.rgb;
    let bright = select(0.4, 1.0, dot(normalize(v.normal), sun().at) > 0.3);
    return Lit(texel * bright, vec3f(0.0), 1.0);
}";
let api = renderer.adapter().api;
renderer.create_technique(TechniqueCode::new("dot3", &[techniques::COMMON, text], api, one_by_one)?);
```

`common.wgsl` in `crates/stage/src/techniques` has sun, sky, lamps, shadows and normal maps as functions, and the files beside it are the rules of the table.

- [ ] Techniques from files of a module, and its own shader file.

<a id="exposure"></a>
## Exposure and glow

The sky names a line of `postfx.txt`, and rooms have `pfx_indoors`. The exposure follows the mean brightness of the picture, what is brighter than a threshold spreads as glow, and one of four curves brings the light into the range of the screen. The numbers have the names of `module_postfx.py`. A scene can have its own:

```json
{"develop": {"curve": 0, "range": 128, "exposure": 0.5882, "mean": 0.9804, "most": 0.9804,
             "threshold": 0.0784, "power": 2.1176, "strength": 1.3725, "amount": 0.1255, "adapts": true}}
```

`"adapts": false` keeps the exposure, and `"develop": null` leaves the light as it is.

<a id="flames"></a>
## Flames and smoke

They are [particles](effects.md) like any other. `particle_systems.txt` says how many there are, how long they live and how their colour, size and alpha change. Gravity is a share of 9.81 m/s², and negative numbers rise. Damping is drag per second, and turbulence are eddies of a size that push with so many m/s².

All of it has burned for six seconds when a place is first drawn. The same run always looks the same, and beyond 200 m nothing burns.

<a id="soldiers"></a>
## Soldiers

`army` in a scene, or `--soldiers`, puts soldiers of the module around a place. Each is a random kind from `troops.txt` with armour, boots and a weapon, wears [what somebody of his number takes](script.md#gear), and has an action that suits his first weapon. The dice are the same every time. Nobody stands inside the box of a prop or on ground steeper than 40 degrees.

<a id="loading"></a>
## Loading

Files are read, decoded and checked on as many threads as the processor has. The calling thread uploads finished work in a fixed order, 4 ms of it per frame unless `--upload` says otherwise, and draws a frame in between. A damaged file is listed under `missing`, and the scene goes on without it. A texture in `TexturesHD` is taken instead of the one in `Textures` with the same name.

<a id="compared-with-the-original"></a>
## Compared with the original

Shapes, places of props and trees, shadows, sky and light agree. These differ:

| Place | Difference |
|---|---|
| Under the open sky | Grass and low bushes, and the patches of a stronger green, lie elsewhere |
| `scn_town_1_arena` | Five trees outside the wall are missing, because their names are not in `flora_kinds.txt` |
| Rooms | Flames have other shapes |

Native itself declares 19 scenes without a file, and scenes ask for 19 items and 12 plants of older versions. `missing` lists them for each place.

<a id="limits-today"></a>
## What is still being built

- [ ] Particles that are whole things, such as the pieces of a gourd.
- [ ] Props move, and their scripts do more than add lights and flames.
- [ ] Lamps do not shine through walls without [shadows of lamps](visuals.md#lamps), which are off at first.
- [ ] Grass bends in the wind.
- [ ] Soldiers stand under arches and in yards.
