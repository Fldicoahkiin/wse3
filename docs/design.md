# Renderer design

[README](../README.md) · **Design** · [Picture](rendering.md) · [Places](places.md) · [Surfaces](surfaces.md) · [Provenance](provenance.md) · [简体中文](zh-CN/design.md)

`openwarband-render` is a renderer library. You describe what each frame shows, and it draws that into an image of yours, on Vulkan or Direct3D 11. It opens no window and runs no message loop, so it works in a program of its own and inside another program's process. The smallest example in Rust is in [Contributing](../CONTRIBUTING.md#library), and one in C is [`frame.c`](../crates/capi/examples/frame.c).

The library knows nothing about Warband. `openwarband-stage` hands it the [places](places.md) and people of the game, `openwarband-surface` reads the [surfaces](surfaces.md) of authors, and `openwarband-capi` is the library for C. The other crates are listed in the [rules for code](../CONTRIBUTING.md#code).

- [Choices](#choices)
- [What the caller gives](#what-the-caller-gives)
- [Conventions](#conventions)
- [Resources](#resources)
- [C interface](#c-interface)
- [One frame](#one-frame)
- [Leaving out what cannot be seen](#leaving-out-what-cannot-be-seen)
- [A crowd](#crowd)
- [Light and material](#light-and-material)
- [Effects](#effects)
- [Extending](#extending)
- [Checking the pictures](#checking-the-pictures)
- [What is still being built](#limits-today)

<a id="choices"></a>
## Choices

<a id="choice-api"></a>
### Graphics API: Vulkan 1.3 and Direct3D 11

Both are behind a thin layer of our own, the trait `gpu::Device`, with one implementation each. Vulkan 1.3 supplies dynamic rendering and synchronization2, which remove render pass objects and most of the barrier code. Direct3D 11 is for Windows machines whose driver stops short of Vulkan 1.3. It needs feature level 11_0, the first with raw buffers in vertex shaders and with compute as a [guaranteed feature](https://learn.microsoft.com/en-us/windows/win32/direct3d11/overviews-direct3d-11-devices-downlevel-intro).

No library that is there already fits. [wgpu](https://github.com/gfx-rs/wgpu), [NVRHI](https://github.com/NVIDIA-RTX/NVRHI) and [SDL GPU](https://github.com/libsdl-org/SDL/blob/main/include/SDL3/SDL_gpu.h) have no Direct3D 11. [bgfx](https://github.com/bkaradzic/bgfx) has no ray tracing interface and wants shaders in a dialect of its own. [Diligent Engine](https://github.com/DiligentGraphics/DiligentEngine) comes closest, but it is a large C++ engine layer whose object model would become our public surface. Our own layer costs a little over 4,000 lines to maintain, and its synchronisation bugs are ours. In return a frame is plain data that either backend executes, shared images and devices of a host need no detour, and Vulkan is not held to what Direct3D 11 can express.

macOS runs Vulkan through a translation driver: KosmicKrisp on Apple silicon with macOS 26, as Khronos [recommends](https://khronos.org/blog/from-portability-to-conformance-a-new-chapter-for-layered-vulkan-on-apple), and [MoltenVK](https://github.com/KhronosGroup/MoltenVK/blob/main/Docs/MoltenVK_Runtime_UserGuide.md) on older systems and Intel Macs.

<a id="choice-shaders"></a>
### Shaders: WGSL through naga

naga turns one WGSL source into SPIR-V for Vulkan and HLSL 5.0 for Direct3D 11, and `d3dcompiler_47.dll`, which comes with the system, turns the HLSL into DXBC. So no compiler has to be shipped. [Slang](http://shader-slang.org/slang/user-guide/targets.html) has the better language, with modules, generics and interfaces, but its compiler would have to come along on every platform. HLSL would need a DXC build with SPIR-V output, which the one in the Windows SDK lacks. If shader code outgrows WGSL, Slang is the one to move to, and only `shader.rs` knows which language is in use.

`shader.rs` rewrites or refuses two things in naga's output, and the naga version is pinned for that reason. Keep the second one in mind when you write shaders:

- naga reads samplers through a Direct3D 12 sampler heap, which FXC rejects for shader model 5.0 (error X3721). `shader.rs` rewrites those declarations to ordinary sampler registers and fails if it meets a form it does not know.
- naga gives every structure and array the memory layout it has in buffers, which Vulkan forbids on variables ([wgpu issue 7696](https://github.com/gfx-rs/wgpu/issues/7696)). **Declare no variable that is a structure, and build it in the expression that returns it.** `shader.rs` rejects a source that declares one.

<a id="choice-language"></a>
### Language: Rust

Archives are untrusted files from mods, and in Rust a bounds error becomes an `Err` and not a memory error. naga, `ash`, `gpu-allocator` and Microsoft's `windows` bindings are all crates, so the build needs no SDK beyond the linker. C++ has more graphics libraries, but none that is needed here is missing in Rust, and other languages can use the C interface.

<a id="choice-files"></a>
### Warband files: our own reader

[OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio) (MIT) reads the same files, but its library is built around an editor: it keeps the texture decoder private, returns textures as RGBA instead of the compressed blocks a GPU wants, and always brings its updater and transfer code. The decoders here are adapted from it, with its licence in [THIRD_PARTY.md](../THIRD_PARTY.md).

<a id="choice-skinning"></a>
### Skinning in the vertex shader

Skinning once in a compute shader saves work when several passes draw the same character, but a thousand soldiers of ten thousand vertices would need several hundred megabytes for the result. Ray tracing needs the vertices in memory, and will take that route for the characters near the camera.

<a id="choice-culling"></a>
### The processor leaves out what is outside of the view, the graphics card what is hidden

Only the processor can leave out a draw call altogether. Testing a box takes about 0.06 microseconds, and recording a call takes 0.2 with Vulkan and 0.5 with Direct3D 11. With culling on the graphics card alone, every mesh would need a call in every pass, most of them for nothing. Whether something is hidden depends on the depth, which never leaves the graphics card, so that test stays there.

<a id="choice-edges"></a>
### A blended surface that writes depth is drawn twice

On a card with blades of grass, what covers at least half blends and writes depth, and the rest, its edges, only blends. So edges are soft, and the empty parts of a card hide neither the grass behind it nor dust and marks. Drawing it once is cheaper, but then pixels of an edge that can hardly be seen still write depth and leave a line around it in the dust behind, and drawing only what covers at least half gives blades of grass hard edges. The price is that such surfaces are drawn twice: 0.6 to 0.9 ms more for the grass of a village, on a Radeon RX 6500 XT at 2160 x 1369.

<a id="choice-eye"></a>
### The exposure stays within an ordinary range of brightness

The eye only adapts when the picture is darker than `dark` or brighter than `bright`. So a place looks the same in every direction and pictures can be compared, but somebody has to say what is ordinary there. Always going towards middle grey would make a night as bright as a day, and looking up at the sky would darken the street. With a fixed exposure, either cellars are black or yards are white.

<a id="what-the-caller-gives"></a>
## What the caller gives

Resources are made ahead of time and named by handles. The library never looks for anything on its own.

| Resource | Data |
|---|---|
| Mesh | Vertices in memory: position, normal, tangent, UV, colour, four joints with weights. 16 or 32-bit indices. The vertices of a dynamic mesh can be replaced every frame |
| Texture | A DDS file path, DDS bytes, or raw pixels with mip levels. Marked as colour (sRGB) or data. Block compressed textures need edges that are multiples of 4, because Direct3D 11 does |
| Material | See the table below |
| Target | Size and format: `Rgba8`, `Bgra8`, or `Rgba16Float`. Optionally shareable with another device, on Direct3D 11 only |

Fields of a material, with linear colours:

| Field | Contents | Default |
|---|---|---|
| `base_color`, `color` | Texture and colour of the surface, multiplied | None, white |
| `normal`, `normal_scale` | Normal map, and what its slope along u and v is multiplied with | None, 1 |
| `reflectance`, `roughness`, `specular` | Reflectance, roughness, and a texture that the reflectance is multiplied with | 0.04, 0.8, none |
| `reflectance_limit` | Most that this product may come to. Steel has about 0.6 and silver 0.95 | 1 |
| `metal` | How much of it is metal, and which colour that reflects | None |
| `finish` | How `specular` is read: `Plain` is as above; `Metallic` as glTF has it, with green for roughness and blue for the share of metal; `Glossy` with alpha for how smooth it is | `Plain` |
| `occlusion`, `occlusion_strength` | Red is the share of ambient light that arrives, and how much that counts | None, 1 |
| `emission`, `emission_map` | Light of its own, which may exceed 1, and a texture for it | 0, none |
| `alpha` | `Opaque`, `Mask`, which leaves out what has less alpha than its number, `Blend`, `Add` or `Multiply` | `Opaque` |
| `margin`, `writes_depth` | For transparent surfaces: below which alpha nothing is drawn, and whether they hide what is drawn behind them later | 0, no |
| `cover` | Up to three surfaces that lie over it, with their shares in red, green and blue of a mask | None |
| `two_sided`, `unlit` | Drawn from both sides; shown in its colour, without light or shadow | No, no |
| `casts_shadow`, `receives_shadow` | Whether it does | Yes, yes |
| `technique` | [Rules for light](#techniques) that a program brings along. Not with `surface` | None |
| `surface` | A [surface function](surfaces.md) of an author. Not with `Multiply` | None |

Then for each frame, one `Frame` value:

| Field | Contents |
|---|---|
| `camera` | Position; right, up and forward axes; left, right, bottom, top at the near distance; near; far. The frustum may be off-centre |
| `lights`, `only_light` | Any number of directional and point lights. A draw can have one point light of its own instead of all |
| `sky`, `ground` | Ambient radiance from above and below |
| `sky_map` | A panorama that lights the scene, in addition to the two colours, and can be its backdrop. How bright it looks and how much it lights are two numbers |
| `fog`, `background`, `time` | Fog colour and density per metre, clear colour, seconds |
| `encoded` | Mix fog, glass and smoke as numbers of the picture and not as light, as older games do |
| `effects` | A switch for each [effect](#effects), with its settings |
| `output` | Exposure, contrast, saturation, an eye that [adapts](#bloom), and one of three tone curves: none, Khronos PBR Neutral, or that of film, which turns bright colours pale and shows a light of your choice as white. With `develop`, [exposure and glow of the original](places.md#exposure) take the place of all of that and of bloom |
| `joints` | Joint matrices of every skeleton in the frame, one after another |
| `draws` | Mesh, material, world transform, colour, texture offset, and a range of `joints` |
| `values` | The values of each draw that has a surface function |
| `order` | Whether transparent draws are sorted far to near, or drawn in your order |
| `previous`, `index` | Transforms and joints of the frame before, and a number that goes up by one |
| `mirror` | Height of level water or another mirror |
| `visuals` | The steps of a [visual pack](visuals.md) with their values, shadows of lamps, and how many of the first draws never move. Without it, the picture is the same to the last bit as before there was such a field |
| `crowd` | [People](#crowd) whom the graphics card puts together |
| `sun_map` | One shadow map of [everything that stands still](#shadows-that-stay), in place of the cascades of `effects` |
| `shades` | [Shadows of people](#shadows-that-stay) on everything that stands still |
| `occlusion_culling` | Whether to leave out [what others hide](#leaving-out-what-cannot-be-seen) |

A draw names its joints as a first index and a count, so the parts of one character can share one set of matrices. A skeleton has up to 65,536 joints, and a draw with more is an error. The list needs no order: draws that share a mesh and a material become one instanced call. It costs least to arrange when it keeps its order from frame to frame.

The size of the picture belongs to the target, not to the frame. An `Rgba16Float` target receives linear HDR with the light of bloom in it. Exposure, contrast and the tone curve are left to whoever takes it from there.

<a id="conventions"></a>
## Conventions

- Right-handed world, Z up, metres. Characters face +Y with their right hand towards +X. These are the axes in Warband's files, so assets need no conversion.
- Matrices are three rows of four numbers, applied to column vectors. The fourth number of a row is the translation.
- Counter-clockwise triangles face the viewer.
- UV origin is the top left of the image. Normal map green points down the image. A normal map holds red, green and blue, or alpha and green with nothing in blue, as DXT5 is often used. BC5 holds red and green alone, and only [techniques](#techniques) read it.
- `Vertex::tangent.w` is the sign that makes `cross(normal, tangent) * w` point down the image. A tangent of zeros leaves the normal map out.
- Colours in a `Frame` are linear. Vertex colours and colour textures are sRGB.
- Depth is reversed: 1 at the near plane, 0 at the far plane.

A left-handed host converts by negating one axis of its transforms, camera axes and joints, and reversing its triangle winding.

<a id="resources"></a>
## Resources

One thread at a time uses a renderer, and in Rust it can be handed from one to another. With many draws it gets a frame ready on all cores, in the pool of `rayon`. `render` returns after submitting; `read` and `wait` block until the GPU is done. Whoever shares a renderer asks `is_behind` before `render` and calls `try_show` in the place of `show`, and then never keeps it while he waits for the card or the screen.

Creating a resource copies its data to memory the GPU can read, and the uploads go out with the next frame, so loading can be spread over as many frames as you like. Up to two frames are in flight. Buffers that change every frame keep one copy per frame in flight, and a write replaces the whole contents. A destroyed resource stays alive until the frames that may use it have finished.

Creating the renderer compiles every shader: about 0.1 s with Vulkan once the driver has them in its cache and 0.5 s before, and 1 s with Direct3D 11. Do that on a loading screen. Drivers for Vulkan keep what they have compiled, and Direct3D 11 does not. For that, a program can name a folder with `keep_shaders_in`: compiled shaders go there, and are read again as long as their text stays the same. The engine uses `openwarband/shaders`.

A shared Direct3D 11 target is a `D3D11_RESOURCE_MISC_SHARED` texture. The renderer either creates it and returns the handle, or opens a handle that you made. The Vulkan backend has the same two calls and reports them as unsupported; `VK_KHR_external_memory_win32` can import the same handles.

`create_screen` takes a window of yours, and `show` copies a `Bgra8` target into it on the graphics card. You make the window, run its messages and keep it alive.

<a id="c-interface"></a>
## C interface

`openwarband_c.dll` exports `openwarband_get_api(version)`. It returns a table of functions, so a program loads the library with `LoadLibrary` and links to nothing. The declarations are in [`openwarband.h`](../crates/capi/include/openwarband.h). `openwarband_build()` gives the version and the commit as text, for reports of problems.

| | |
|---|---|
| Version | The upper 16 bits change when programs have to be built again, the lower 16 when something is added. A library answers `NULL` to a version it cannot serve |
| Structures | Those that may grow start with `struct_size`. What an older program does not know keeps its default |
| Added in 1.1 | Surfaces over a material, the part that is metal, surfaces without shadows, half float textures, the third tone curve, a separate light of the sky map, occlusion culling, and `steady` |
| Added in 1.2 | Bloom, contrast, saturation, the light that is shown as white, and an eye that adapts |
| Layout | Fixed-width integers, floats and pointers. Choices and switches are `uint32_t`, checked on the way in |
| Errors | A function returns 0 or a code. `last_error` has the text |
| Panics | Caught at the boundary and returned as `OPENWARBAND_ERROR_INTERNAL`. The renderer can then only be destroyed |
| Threads | Calls from another thread than the creator's return an error. With many draws, `render` uses a pool of threads of its own |
| Runtime | The Visual C++ runtime is linked in. The library needs nothing but Windows |

C has static and dynamic meshes, textures from files or memory, every effect, both ways to share a Direct3D 11 target, images of a frame's layers, and timings. Only Rust has `create_screen`, `show`, sheets and `render_over`. Fields of materials that are still missing are in [what is still being built](#limits-today).

The header is generated from the Rust declarations, and a test fails when they differ. How to add a field to a structure is written at the top of `crates/capi/src/versions.rs`.

<a id="one-frame"></a>
## One frame

First the frame is checked: every handle exists, every joint range is inside `joints` and long enough for its mesh, every setting makes sense. Then draws outside of the view and of every cascade are left out, and the rest is sorted by state, material and mesh.

| Pass | Writes | Runs |
|---|---|---|
| `sky` | Blurred copies of the sky map, for each roughness and for diffuse light | Once for each sky map |
| `shadows of the scene` | One depth map of everything that stands still | Once, in `create_sun_map` |
| `shadow 0` to `shadow 3` | A depth map for each cascade, 2048 x 2048 | With shadows, unless there is a `sun_map` |
| `people's shadows` | A small depth map of one person | With `shades`, for each picture that has a new name |
| `cull` | The draws that the depth of the frame before does not hide | With occlusion culling |
| `lamp maps` | Six depth maps for each lamp, drawn again only when something in them changes | With `visuals`, if lamps cast shadows |
| `surfaces` | Depth, normals, motion, and how many metres away each pixel is. After it, `scene` draws only what is seen | With `visuals` |
| `mirror` | The scene as a level mirror shows it, at half the size | With `mirror` in the frame, and draws that come `after` in the view |
| `scene` | HDR colour and depth. With ambient occlusion or temporal antialiasing also ambient light, normals and motion | Always |
| `cull again`, `scene again` | Tiles of the depth so far, and the draws that they do not hide after all | With occlusion culling |
| `occlusion`, `occlusion blur`, `compose` | Share of ambient light that arrives, then colour with ambient light | With ambient occlusion |
| `copy`, `after` | A copy of the colour, and the draws whose [technique](#techniques) reads it, such as water | With such draws in the view |
| `transparent` | Transparent draws over the composed colour | With ambient occlusion, temporal antialiasing or `after`. Otherwise they are part of `scene` |
| `strokes` | Triangles that change with every picture. They read the depth of the scene, to fade in front of surfaces or to be painted onto them | With `Over::strokes` |
| `temporal` | Colour blended with the frame before | With temporal antialiasing |
| `adaptation` | How bright the picture is on the whole, and how far the eye has got used to it | With `adaptation` or `develop` in the output |
| `bloom` | What is brighter than white, in smaller and smaller images and back | With bloom |
| `shrink`, `glow` | A small copy of the picture, and what is bright in it, blurred | With `develop` in the output |
| `output` | Exposure, bloom, contrast, tone curve, sRGB, into the target | For 8-bit targets |
| `sheets` | Flat pieces over the finished picture, for menus and texts. They are mixed as the numbers of the screen, like the menus of the game. A sheet stays on the card until it is replaced | With `Over::sheets` |

Passes are data: a name, attachments and a list of draw calls, or a name and a list of compute shaders. A backend walks the list. The Vulkan one derives image layouts and barriers from the attachments and bindings, and puts a barrier between any two compute shaders. The Direct3D 11 one unbinds what would conflict.

An instance finds its data through a vertex stream of indices. Do not use `SV_InstanceID` or `InstanceIndex` for that: they disagree about the first instance, and the culling shader writes the stream directly.

<a id="leaving-out-what-cannot-be-seen"></a>
## Leaving out what cannot be seen

What is outside of the view is always left out. A box around each draw, which follows its joints, is tested against the planes of the camera and of each cascade.

What others hide is left out only with `Frame::occlusion_culling`. That takes two rounds, so nothing that is seen can be missing:

1. The boxes of all opaque draws in the view are tested against the depth of the frame before. What is not hidden there is drawn.
2. The depth so far is reduced to tiles of 8 pixels, each with its farthest depth, and to tiles of twice the size five times over. What the first round left out is tested against these, and drawn if it is not hidden after all.

A box is hidden if its nearest point lies behind the farthest depth of the up to four tiles that it touches. The compute shaders that write the list of instances keep them in their order. So a frame is the same picture every time, and the same picture as without culling.

Whether it pays depends on what is hidden. A thousand soldiers in a village, 1920 x 1080, every effect, Radeon RX 6500 XT, milliseconds of the card for the whole frame, median of five runs:

| Seen from | Opaque draws in the view | Drawn | Vulkan, off and on | Direct3D 11, off and on |
|---|---:|---:|---:|---:|
| Among them, finest meshes | 5,930 | 2,583 | 12.0 → 11.2 | 12.5 → 11.7 |
| A hill 110 m away, finest meshes | 6,387 | 1,329 | 9.6 → 8.1 | 10.1 → 8.6 |
| Behind a slope, 75 m away, finest meshes | 7,233 | 1,181 | 8.7 → 7.0 | 8.9 → 7.1 |
| Among them, with [levels of detail](places.md#levels-of-detail) | 5,925 | 2,564 | 8.6 → 8.7 | 9.1 → 9.2 |
| The hill, with levels of detail | 6,381 | 1,318 | 7.0 → 7.1 | 7.3 → 7.4 |
| Behind the slope, with levels of detail | 7,227 | 1,176 | 5.7 → 5.8 | 5.7 → 5.8 |

The two rounds cost 0.3 ms of the card, and 0.1 ms of the thread with Vulkan and 0.2 to 0.5 ms with Direct3D 11. So it pays for meshes with many triangles, and not for crowds whose far soldiers are coarse already.

<a id="steady"></a>
**Turn on `DeviceOptions::steady` when pictures are compared.** Direct3D 11 drivers draw with a shader while they go on improving it, and then swap it. The two may round the last bit another way: in the first picture on a Radeon, one pixel of 518,400 differed by 1 of 255. With `steady` the driver does not do that, and the calling thread takes about 1.4 times as long, so leave it off for playing. Vulkan compiles everything before it draws and does not need it.

<a id="crowd"></a>
## A crowd

Ten thousand people with all that they wear are more draws than a processor gets ready in time. `add_member` leaves one of them to the graphics card: each part in all its levels of detail, and the bone that it hangs from. After that, `Frame::crowd` only says where everybody is, between which two poses and how far, at which level of detail he is drawn, and which of his pieces are not to be seen. A pose is sent once, with 20 bytes for a bone.

Compute shaders blend the poses, put the parts of the level of detail that is asked for where they belong, and list what the camera, each cascade and the mirror see. The order stays the same, so a frame is the same picture every time. The turn of a bone is rounded to 1/32,767, which comes to less than 0.05 mm at the end of an arm.

What blends, what is drawn after the rest, and what a function of an author moves or paints cannot be part of it. `add_member` then gives nothing, and the caller draws the person as before. Shadows of lamps only know ordinary draws.

A mesh that only a few people have, such as a face, is left out as long as nobody who wears it is near enough to be drawn with it. Each mesh is a draw call in each view, however few people it shows.

<a id="light-and-material"></a>
## Light and material

A surface has a base colour, a reflectance (the share of light it mirrors straight back, 0.04 for anything but metal) and a roughness. The highlight is Cook-Torrance with the GGX distribution, height-correlated Smith masking and Schlick's Fresnel term. What is not mirrored is diffuse.

A material can say how much of its surface is metal, and which colour that reflects. Metal has no colour but that of its reflection, so the colours of vertices and draws are multiplied with it, as glTF asks. They never touch the reflectance of the rest. Materials of the game have no metal part: a colour there is paint, such as that of a team, and leaves the highlight as it is.

`Finish::Metallic` is for models that come from glTF, where paint and metal share one colour. Where the surface is metal, it reflects that colour and nothing else comes back from it.

Surfaces that lie over another one mix its colour and normal before any light is worked out, by the shares in a mask. The ground of the game's scenes is made that way.

<a id="techniques"></a>
### Rules of your own

A material with a `technique` leaves all of the above to a function in WGSL. It gets a point of the surface and returns its direct light, its ambient light and its alpha:

```rust
let text = "fn technique(v: Varying) -> Lit {
    let texel = textureSample(base_map, surface_sampler, v.uv) * material.color * v.color;
    let bright = select(0.4, 1.0, dot(normalize(v.normal), lights[0].place.xyz) > 0.3);
    return Lit(texel.rgb * bright, vec3f(0.0), texel.a);
}";
let code = TechniqueCode::new("toon", &[text], renderer.adapter().api, one_by_one)?;
let id = renderer.create_technique(code);
let technique = Technique { id, second: None, around: None, gloss: [0.0; 3], power: 1.0, after: false };
let material = Material { technique: Some(technique), ..Material::default() };
```

The function sees everything that `mesh.wgsl` and `scene.wgsl` declare: the textures, the lights, `shadow_light` and `surface_normal`. `second`, `around`, `gloss` and `power` mean what the function makes of them. With `after`, the material is drawn when everything opaque is there, and `seen_behind`, `room_behind` and `seen_in_mirror` tell what lies behind it, how far away, and what the mirror of the frame shows. Shadow maps, fog and transparency work as for any other material. All [materials of the game](places.md#materials) are made like this.

This is for programs. Authors of plugins write a [surface](surfaces.md), which is checked and cannot stop the graphics card.

<a id="from-highlight"></a>
### From the game's materials

The game describes a highlight by a colour and an exponent, and a texture that scales the colour. `from_highlight` reads them as the classic highlight `color * cos^exponent`, with the cosine between the normal and the half vector. That reading is an assumption. Highlights that are drawn with it lie in the same places as in the original and look about as wide.

The conversion keeps two things the same, with `p` for the exponent:

- The peak. GGX and a normalised `cos^p` are equally high in the middle when `alpha^2 = 2 / (p + 2)`. Roughness is the square root of `alpha`.
- The energy. Seen from straight above, light from the whole hemisphere comes back as `color * 8 / (p + 2) * (1 - 2^(-(p + 2) / 2))`. The reflectance is that, divided by what the masking lets through: `1 - alpha^2 * (1.77 - 1.085 * alpha)`, a fit to the integral. Of the 114 materials of the game with such a texture, none is more than 1.1 % off.

Three rules belong to the game and live in `openwarband-stage`:

- A material without the texture gets the 0.04 of ordinary surfaces, as the game shows no highlight.
- Steel in the game's textures often comes out brighter than any metal. Reflectance is limited to 0.6, about that of iron and steel, without a change of colour.
- Skin materials keep an aged face and its normal map in the slots of the second texture and of the highlight. They get 0.04 as well.

<a id="sky"></a>
### Sky

A `SkyMap` is a panorama with rows of equal height: the middle of the image is towards +Y, the right half towards +X, the top row straight up. It adds diffuse light and, with highlights on, reflections.

The game's own skies cover the upper half only and run the other way around, with rows that are stretched towards the horizon. `openwarband-stage` unfolds them by the texture coordinates of the sky mesh, and can put their pairs of images together to a high range. Next to the ambient light, the sun of the original is about half as strong as `Data/skyboxes.txt` says. The table gives no units, so [Places](places.md#light) uses factors that were measured.

<a id="effects"></a>
## Effects

All are on by default. Each can be turned off for a caller that has its own.

| Effect | How | Default settings |
|---|---|---|
| Normal maps | Tangent space, from red, green and blue | |
| Highlights | As [above](#light-and-material). Off, surfaces are Lambert | |
| Shadows | Of the first directional light that asks for them. Up to four cascades, in even steps with a `split` of 0 and by a constant ratio with 1. Edges are filtered with 24 samples on a disc that follows the slope of the surface | Distance 80 m, 4 cascades, 2048 texels, `split` 0.8, softness 2 cm |
| Ambient occlusion | Horizons in the depth image along two lines per pixel, after Jimenez et al., "Practical Realtime Strategies for Accurate Indirect Occlusion", 2016. Darkens ambient light only. Off in places of the game, whose original has none | Radius 0.6 m, strength 1 |
| Temporal antialiasing | Eight shifts within a pixel, a history that follows the motion of every point, cut off at the colours around the pixel | |
| [Bloom](#bloom) | Light above white spreads through images of half the size, a quarter and so on, after Jimenez, "Next Generation Post Processing in Call of Duty: Advanced Warfare", 2014 | Strength 0.25, spread 2 |

A cascade covers a sphere, whose size depends on the frustum alone, and its centre moves by whole texels. So shadows do not crawl when the camera moves.

<a id="shadows-that-stay"></a>
**Shadows that stay** cost a frame nothing but the look at them. `create_sun_map` draws once what the sun sees of everything in a box, and frames with this `sun_map` have no cascades. Four samples smooth its edges.

People throw theirs with `shades`. Each has a picture of his own as the sun sees him, and goes on with it until the caller gives it another name. So the caller decides how often somebody is drawn anew. Between picture and a sheet with an outline there is any mixture. Surfaces look up in a grid of 32 × 32 cells across the light whose shadows reach them, and up to 128 people can have one at the same time. These shadows do not fall on people.

**Temporal antialiasing needs `Previous`**, the transform of each draw and all joints of the frame before. Without it a frame is drawn as if the effect were off, and starts a new history. Leave it out after a cut.

Transparent draws blend, add or multiply. They are sorted by the distance of their origins, or drawn as given. Blended ones that write depth cast shadows where they cover by at least half. Pixels below `margin` are left out, and clear ones always are.

<a id="bloom"></a>
Bloom begins at white, after the exposure. A picture with nothing brighter is the same with and without it, to the last bit, so dark parts do not turn grey. The brightest channel decides, and embers glow that are only brighter than white in red. No colour of a point counts for more than 2, or the disc of the sun, hundreds of times as bright as white, would fill the picture. The width of the halo was measured around trees and towers in pictures of the original, where its middle spread is 1.75 % of the height of the picture.

`Output::adaptation` turns on the eye. It measures the mean of the logarithm of brightness, in steps of twice as much light with white at 0. As long as that lies between `dark`, which is -6.5 by default, and `bright`, which is -1, nothing changes, and an ordinary view keeps the exposure that was chosen for the place. Beyond that the eye adapts. After `seconds`, 0.4 by default, a third of the way is left, and going to a darker place takes three times as long. After a cut it sees at once.

Contrast turns brightness around middle grey, which is 0.18, and leaves the hue.

Time per frame on a Radeon RX 6500 XT with a Ryzen 5 5600, 1280 x 720, release build, median of three runs of 400 frames. *Thread* is the calling thread inside `render`, and *card* is the sum of the passes by timestamp queries, both in milliseconds.

| On, thread / card | Vulkan, 451 draws | Direct3D 11, 451 draws | Vulkan, 4,496 draws | Direct3D 11, 4,496 draws |
|---|---:|---:|---:|---:|
| None | 0.07 / 0.3 | 0.13 / 0.3 | 0.54 / 1.5 | 0.61 / 1.6 |
| Normal maps | 0.07 / 0.3 | 0.15 / 0.3 | 0.53 / 1.5 | 0.60 / 1.6 |
| Highlights | 0.07 / 0.3 | 0.14 / 0.4 | 0.53 / 1.5 | 0.60 / 1.6 |
| Sky map | 0.07 / 0.3 | 0.14 / 0.4 | 0.54 / 1.6 | 0.61 / 1.7 |
| Shadows | 0.12 / 1.0 | 0.25 / 1.0 | 0.74 / 4.3 | 0.88 / 4.4 |
| Ambient occlusion | 0.11 / 0.7 | 0.17 / 0.8 | 0.56 / 2.1 | 0.62 / 2.2 |
| Temporal antialiasing | 0.11 / 0.5 | 0.17 / 0.6 | 0.71 / 1.8 | 0.76 / 2.0 |
| All, with a sky map | 0.19 / 1.9 | 0.33 / 1.9 | 0.94 / 5.8 | 1.07 / 5.9 |

Bloom takes another 0.24 ms and the eye 0.12 ms at 2160 x 1369, whatever is in the picture. Shadows cost the most, and fewer cascades or a shorter distance help first.

<a id="extending"></a>
## Extending

| To add | Do this |
|---|---|
| An effect | Write a WGSL file, create its pipeline in `Renderer`, and add a pass between the scene and the output. Bindings are read from the shader. Give it a switch in `Effects` |
| A compute shader | Make its pipeline with `Device::create_compute` and add a pass with `Steps::compute`. Buffers of the kinds `Work` and `Arguments` can be written by a shader and then feed instances and draws. `cull.rs` uses all of it |
| A feature only one backend has | Ask `Capabilities` for it, and never which backend it is. There are `ray_query`, `mesh_shader` and `draw_indirect_count` |
| A backend | Implement `gpu::Device`: buffers, textures, pipelines, bindings, submit, read back. Add the shader format to `shader.rs` if it is neither SPIR-V nor HLSL |

`openwarband-surface` reads and checks the surfaces of authors without a graphics card. `SurfaceCode::new` puts one into the shaders of the scene and of shadow maps, on any thread, and `Renderer::create_surface` takes it. Lines of the engine's shaders that begin with `//@` are only there for such materials, so all others cost what they did.

<a id="checking-the-pictures"></a>
## Checking the pictures

These still have to hold after a change of the renderer. The tests draw the game's own files on one graphics card through both backends, and [Tests](../CONTRIBUTING.md#checks) says how to set them up and run them. The pictures to compare with come from `tests/reference/reference.py`, which reads, poses, projects and rasterises on its own.

| What is compared | Limit |
|---|---|
| Both backends, without anisotropic filtering and effects | No pixel differs |
| Both backends with 16x anisotropic filtering, which each driver samples its own way. A few pixels at alpha-tested edges change sides | Mean difference below 0.25 of 255; at most 0.3 % of pixels differ by more than 8 |
| Both backends with every effect, a sky, and all three kinds of transparency | Mean difference below 0.1; at most 0.1 % of pixels differ by more than 8 |
| Occlusion culling on and off, while a wall slides past a hundred squares, and with a thousand soldiers in a village | No pixel differs |
| A picture from the C program and one from Rust, on Vulkan and by both ways to share with Direct3D 11 | No byte differs |
| Outline of a soldier and the script | At most 0.05 % of the covered pixels |
| Joint matrices and the script | 0.00002 per element |
| The last of 65,536 joints moves its vertices | Exact |
| Shadow on the ground and the figure projected along the light by the script | At most 3 % of its pixels, none further than 4 pixels from the edge |
| Cascades and the published split and the corners of the view, over 24 camera positions | Corners inside with room for the filter; points stay in place between texels |
| Motion of every pixel of a running soldier, with a moving camera, and the script | Mean error 0.02 pixels |
| Highlights of 12 surfaces and lights and the published model in double precision | 0.5 % |
| Converted materials and the integral of both models | 3 % of the energy |
| Normals of a leaning square that is stretched and mirrored, and their slope | 0.002 |
| Bloom on and off, in a picture with 48 colours up to white | No byte differs |
| Light that bloom adds around a square | Falls evenly to all sides within 3 %, and 85 to 105 % of it arrives |
| A light of two pixels that moves in 16 steps | The light around it changes by at most 15 % |
| Contrast, saturation, the light that is shown as white, and an eye in front of walls of -7 and 0, and values by hand | 1, 1, 1 and 3 of 255 |

A new test needs a minimum share of covered pixels, so that two empty pictures do not pass. Tests with temporal antialiasing draw a fixed number of frames from an empty history. Tests on Vulkan run with the validation layer and its synchronisation checks, and fail if it has anything to say.

<a id="limits-today"></a>
## What is still being built

- [ ] More than one light casts shadows, point lights too.
- [ ] Many lights cost little: each pixel only looks at those that reach it.
- [ ] Transparent surfaces leave their motion, and stay sharp when they move.
- [ ] Transparent draws and shadow maps leave out what is hidden behind something else.
- [ ] Meshes without tangents get them, and show their normal map.
- [ ] Beards follow the shape of a face. Faces and hair do already.
- [ ] The C interface has `normal_scale`, `margin`, `occlusion`, `emission`, `finish`, `surface` and `technique` too, and `only_light`, `values`, `encoded` and `develop` of a `Frame`.
- [ ] Run on a real machine with Linux, and with graphics cards of all makers. So far the pictures come from one card on Windows, in programs of 64 and of 32 bits, and from an Apple M1.
