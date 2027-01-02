// Surfaces under light. Everything is computed in linear space; colours are HDR radiance.
//
// Lines that begin with a slash, a slash and an at sign are for surfaces that have a function of an
// author. They are taken into a second version of this shader, see surface.rs. Those that begin with a slash, a slash
// and an ampersand are for frames with visuals: other passes have found out before how open each point is to the light,
// and lamps have shadows. See visuals.rs.

struct Frame {
    // World to clip space, moved by a part of a pixel for temporal antialiasing.
    view_projection: mat4x4f,
    // World to clip space of this frame and of the one before, not moved.
    steady: mat4x4f,
    steady_before: mat4x4f,
    // World to the depth map of each cascade: xy from 0 to 1, z depth.
    cascades: array<mat4x4f, 4>,
    // View depth at which each cascade ends, and the width of its texels in metres.
    cascade_ends: vec4f,
    cascade_texels: vec4f,
    eye: vec4f,
    forward: vec4f,
    // Direction through the top left corner of the image, and its change towards the other corners.
    corner: vec4f,
    across: vec4f,
    down: vec4f,
    // Ambient radiance arriving from straight up and straight down. The last number of `ground` is 1 if the
    // picture holds light to the power of 1 / 2.2.
    sky: vec4f,
    ground: vec4f,
    // rgb radiance of a white texel of the sky map as it is seen, a its turn in radians
    sky_strength: vec4f,
    // The same as it lights the scene.
    sky_radiance: vec4f,
    // rgb colour, a density per metre
    fog: vec4f,
    // x lights, y index of the light with shadows or -1, z cascades, w softness of shadows in metres
    counts: vec4f,
    // x normal maps, y specular, z sky map, w 1 when things have a place before
    switches: vec4f,
    // x seconds, y 1 to keep ambient light apart, z resolution of the shadow maps, w factor of highlights
    // in the techniques of games that count light as Warband does
    numbers: vec4f,
    // World to clip space of the picture in the mirror
    mirror: mat4x4f,
    // Distance is y / (depth + x)
    depth: vec4f,
    // Fog near the ground: x the height below which it begins, y one over the metres until it is as thick as it gets,
    // z how much thicker than above it is there, or 0
    low_fog: vec4f,
    // Waves on level water: xy radians of a wave for each metre, z radians that they have gone, w how steep they are,
    // or 0
    swell: vec4f,
    // x 1 if the first map of the sun shows the whole scene, y 1 if people have shades
    kept: vec4f,
}

// The shadow of somebody on what stands still, across the light.
struct Shade {
    // Of his picture: x to the right, y up and z towards the light, and half of its side in metres
    picture: vec4f,
    // Of the sheet: its middle, and half of its width and height
    sheet: vec4f,
    // What the picture and the sheet take away of the light, the number of the picture, and half of how deep it is
    strength: vec4f,
}

const SHADE_CELLS: u32 = 32u;

struct Shades {
    // To the right, up and towards the light
    across: vec4f,
    up: vec4f,
    towards: vec4f,
    // xy lower left corner of the cells, zw cells in a metre
    cells: vec4f,
    // Of the image with all pictures: the share of its width and height that one of them has, half of a texel of that one,
    // and how many lie side by side
    tiles: vec4f,
    // Steps to the other points that are mixed with one at the upper edge of a picture, two in each
    taps: array<vec4f, 2>,
    list: array<Shade, 128>,
    // For each cell a bit for every shade that reaches into it
    reach: array<vec4u, 1024>,
}

struct Light {
    // w is 0 for a direction towards the light, 1 for a position
    place: vec4f,
    // rgb irradiance (directional) or intensity (point), a range in metres
    color: vec4f,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> joints: array<Affine>;
@group(0) @binding(3) var<storage, read> lights: array<Light>;
// In the order of `instances`.
@group(0) @binding(4) var<storage, read> places_before: array<Affine>;
@group(0) @binding(5) var<storage, read> joints_before: array<Affine>;
@group(0) @binding(6) var shadow_map: texture_depth_2d_array;
@group(0) @binding(7) var shadow_sampler: sampler_comparison;
// Radiance of the sky map, blurred by roughness from layer to layer. The last is irradiance / pi.
@group(0) @binding(8) var sky_light: texture_2d_array<f32>;
@group(0) @binding(9) var sky_map: texture_2d<f32>;
@group(0) @binding(10) var sky_sampler: sampler;
// For techniques that are drawn after the rest: the picture so far, its depth, and what the mirror shows. White for
// all others.
@group(0) @binding(11) var behind: texture_2d<f32>;
@group(0) @binding(12) var behind_depth: texture_2d<f32>;
@group(0) @binding(13) var mirrored: texture_2d<f32>;
@group(0) @binding(14) var<storage, read> shades: Shades;
@group(0) @binding(15) var shade_pictures: texture_2d<f32>;
@group(0) @binding(16) var shade_sheet: texture_2d<f32>;

//& struct Masks {
//&     // x 1 if a step has written `open_image`, y 1 if steps have written the images for lamps, z 1 if steps have looked
//&     // at the maps of the sun themselves, w 1 if they have looked at those of the lamps
//&     made: vec4f,
//& }
//& @group(3) @binding(0) var<uniform> masks: Masks;
//& @group(3) @binding(1) var<uniform> lamps: Lamps;
//& // For each light its place among the lamps with maps, or more than there are
//& @group(3) @binding(2) var<storage, read> lamp_numbers: array<u32>;
//& @group(3) @binding(3) var lamp_maps: texture_depth_2d_array;
//& @group(3) @binding(4) var lamp_maps_moving: texture_depth_2d_array;
//& // Metres to what covers each pixel
//& @group(3) @binding(5) var depth_image: texture_2d<f32>;
//& // Share of light that arrives there: red from the sun, green from all around, blue from every lamp
//& @group(3) @binding(6) var open_image: texture_2d<f32>;
//& // The same for each lamp with maps
//& @group(3) @binding(7) var lamps_image_0: texture_2d<f32>;
//& @group(3) @binding(8) var lamps_image_1: texture_2d<f32>;
//&
//& // What the images have for this pixel, if the surface is the one that they were made for
//& var<private> covers_pixel: bool;
//& var<private> opened: vec4f;
//& var<private> lamps_opened_0: vec4f;
//& var<private> lamps_opened_1: vec4f;
//& // The direction that the triangle faces
//& var<private> faces: vec3f;
//&
//& fn look_up(v: Varying) {
//&     let at = vec2i(v.clip.xy);
//&     let metres = away(v.clip.z);
//&     covers_pixel = abs(textureLoad(depth_image, at, 0).r - metres) < metres * 0.0002 + 0.0005;
//&     opened = vec4f(1.0);
//&     lamps_opened_0 = vec4f(1.0);
//&     lamps_opened_1 = vec4f(1.0);
//&     let plane = normalize(cross(dpdx(v.world), dpdy(v.world)));
//&     faces = select(plane, -plane, dot(plane, v.normal) < 0.0);
//&     if covers_pixel && masks.made.x != 0.0 {
//&         opened = textureLoad(open_image, at, 0);
//&     }
//&     if covers_pixel && masks.made.y != 0.0 {
//&         lamps_opened_0 = textureLoad(lamps_image_0, at, 0);
//&         lamps_opened_1 = textureLoad(lamps_image_1, at, 0);
//&     }
//&     // All lamps at once, and not one by one where they are added up: some compilers let every pixel pay for a look at
//&     // the maps that stands in there, even if hardly any takes it.
//&     if material.limits.z != 0.0 && (!covers_pixel || masks.made.w == 0.0) {
//&         for (var n = 0u; n < lamps.count; n++) {
//&             let way = v.world - lamps.list[n].place;
//&             if dot(way, way) < lamps.list[n].reach * lamps.list[n].reach {
//&                 var open = 0.0;
//&                 if covers_pixel {
//&                     open = lamp_open(n, v.world, faces);
//&                 } else {
//&                     open = lamp_glance(n, v.world, faces);
//&                 }
//&                 let own = vec4u(0u, 1u, 2u, 3u) == vec4u(n % 4u);
//&                 lamps_opened_0 *= select(vec4f(1.0), vec4f(open), own & vec4<bool>(n < 4u));
//&                 lamps_opened_1 *= select(vec4f(1.0), vec4f(open), own & vec4<bool>(n >= 4u));
//&             }
//&         }
//&     }
//& }
//&
//& // Share of the light of a lamp that counts right beside it. A flame is no point, and no surface gets more light
//& // from it than the flame has. The light comes near that slowly, as the bright end of a film does.
//& fn held_back(light: u32, world: vec3f) -> f32 {
//&     let half = lamps.brightest * 0.5;
//&     let way = lights[light].place.xyz - world;
//&     let color = lights[light].color.rgb;
//&     let bright = max(color.r, max(color.g, color.b)) / PI / max(dot(way, way), 1e-4);
//&     if half <= 0.0 || bright <= half {
//&         return 1.0;
//&     }
//&     return half * (2.0 - exp(1.0 - bright / half)) / bright;
//& }
//&
//& // Share of the light of a lamp that arrives, by its place among all lights.
//& fn lamp_light(light: u32, world: vec3f) -> f32 {
//&     let n = lamp_numbers[light];
//&     let arrives = opened.b * held_back(light, world);
//&     if n >= lamps.count || material.limits.z == 0.0 {
//&         return arrives;
//&     }
//&     let open = select(lamps_opened_0, lamps_opened_1, n >= 4u)[n % 4u];
//&     return arrives * mix(1.0, open, lamps.list[n].shadow);
//& }

const SKY_LAYERS: i32 = 6;

struct Varying {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) tangent: vec4f,
    @location(3) uv: vec2f,
    @location(4) color: vec4f,
    // x, y and w of the steady clip position, now and in the frame before
    @location(5) now: vec3f,
    @location(6) before: vec3f,
    // 0 for what follows joints, 2 for what somebody wears or holds, 1 for the rest
    @location(7) @interpolate(flat) still: f32,
    @location(8) @interpolate(flat) light: u32,
    //@ @location(9) rest: vec3f,
    //@ @location(10) rest_normal: vec3f,
    //@ @location(11) @interpolate(flat) values: u32,
}

// What the scene pass leaves for later ones.
struct Layers {
    @location(0) color: vec4f,
    @location(1) ambient: vec4f,
    @location(2) normal: vec4f,
    @location(3) motion: vec2f,
}

@vertex fn vertex(v: Corner) -> Varying {
    let instance = instances[v.instance];
    let skinned = instance.first_joint < ON_SOMEBODY;
    let at = v.joint + instance.first_joint;
    var position = v.position;
    var normal = v.normal;
    var tangent = v.tangent.xyz;
    if skinned {
        let skin = weighted(joints[at.x], joints[at.y], joints[at.z], joints[at.w], v.weight);
        position = point(skin, position);
        normal = direction(skin, normal);
        tangent = direction(skin, tangent);
    }
    var world = point(instance.place, position);
    //@ let first = value_places[v.instance];
    //@ let corner = vec4f(linear(v.color.rgb), v.color.a) * instance.color;
    //@ let rest_normal = normalize(v.normal);
    //@ let faces = normalize(upright(instance.place, normal));
    //@ let uv = v.uv + instance.uv_offset;
    //@ load_now(first);
    //@ world += moved(Vertex(v.position, rest_normal, world, faces, uv, corner));
    var now = vec3f(0.0);
    var before = vec3f(0.0);
    if frame.switches.w != 0.0 {
        var old = v.position;
        if skinned {
            old = point(
                weighted(
                    joints_before[at.x],
                    joints_before[at.y],
                    joints_before[at.z],
                    joints_before[at.w],
                    v.weight,
                ),
                old,
            );
        }
        old = point(places_before[v.instance], old);
        //@ // It turns so little in a frame that the way it faces now will do.
        //@ load_before(first);
        //@ old += moved(Vertex(v.position, rest_normal, old, faces, uv, corner));
        now = (frame.steady * vec4f(world, 1.0)).xyw;
        before = (frame.steady_before * vec4f(old, 1.0)).xyw;
    }
    return Varying(
        frame.view_projection * vec4f(world, 1.0),
        world,
        upright(instance.place, normal),
        vec4f(direction(instance.place, tangent), v.tangent.w),
        v.uv + instance.uv_offset,
        vec4f(linear(v.color.rgb), v.color.a) * instance.color,
        now,
        before,
        select(select(1.0, 2.0, instance.first_joint == ON_SOMEBODY), 0.0, skinned),
        instance.light,
        //@ v.position,
        //@ rest_normal,
        //@ first,
    );
}

// Movement on the image since the frame before, right and down.
fn motion(now: vec3f, before: vec3f) -> vec2f {
    if frame.switches.w == 0.0 {
        return vec2f(0.0);
    }
    return (now.xy / now.z - before.xy / before.z) * vec2f(0.5, -0.5);
}

// What the textures say about a surface, with the colours of the material.
struct Texels {
    color: vec4f,
    // In the surface's own space, from 0 to 1. Green points down the image.
    normal: vec3f,
}

// A normal map holds x, y and z in red, green and blue, or x in alpha and y in green with nothing in
// blue, where z is what is left of a length of 1.
fn unpacked(texel: vec4f) -> vec3f {
    let x = texel.a * 2.0 - 1.0;
    let y = texel.g * 2.0 - 1.0;
    let z = sqrt(max(1.0 - x * x - y * y, 0.0));
    return select(texel.rgb, vec3f(texel.ag, z * 0.5 + 0.5), texel.b < 0.05);
}

fn covered(below: Texels, share: f32, color: vec3f, normal: vec3f) -> Texels {
    let mixed = vec4f(mix(below.color.rgb, color, share), below.color.a);
    return Texels(mixed, mix(below.normal, normal, share));
}

fn texels(uv: vec2f) -> Texels {
    var out_color = textureSample(base_map, surface_sampler, uv) * material.color;
    var out_normal = unpacked(textureSample(normal_map, surface_sampler, uv));
    if material.cover_options.w == 0.0 {
        return Texels(out_color, out_normal);
    }
    let level = vec3f(0.5, 0.5, 1.0);
    out_normal = select(level, out_normal, material.options.y != 0.0);
    let at = uv * material.cover_place.xy + material.cover_place.zw;
    let repeats = vec3f(material.cover[0].a, material.cover[1].a, material.cover[2].a);
    // A surface that is left out repeats zero times.
    let shares = select(
        vec3f(0.0),
        textureSample(cover_mask, mask_sampler, at).rgb,
        repeats != vec3f(0.0),
    );
    let uv_0 = uv * repeats.x;
    let uv_1 = uv * repeats.y;
    let uv_2 = uv * repeats.z;
    let has = material.cover_options.xyz != vec3f(0.0);
    let first = covered(
        Texels(out_color, out_normal),
        shares.r,
        textureSample(cover_base_0, surface_sampler, uv_0).rgb * material.cover[0].rgb,
        select(level, unpacked(textureSample(cover_normal_0, surface_sampler, uv_0)), has.x),
    );
    let second = covered(
        first,
        shares.g,
        textureSample(cover_base_1, surface_sampler, uv_1).rgb * material.cover[1].rgb,
        select(level, unpacked(textureSample(cover_normal_1, surface_sampler, uv_1)), has.y),
    );
    return covered(
        second,
        shares.b,
        textureSample(cover_base_2, surface_sampler, uv_2).rgb * material.cover[2].rgb,
        select(level, unpacked(textureSample(cover_normal_2, surface_sampler, uv_2)), has.z),
    );
}

fn surface_normal(v: Varying, texel: vec3f) -> vec3f {
    let normal = normalize(v.normal);
    let sample = texel * 2.0 - 1.0;
    let along = v.tangent.xyz - normal * dot(normal, v.tangent.xyz);
    let mapped = max(material.options.y, material.cover_options.w) * frame.switches.x;
    if mapped == 0.0 || dot(along, along) < 1e-8 {
        return normal;
    }
    let tangent = normalize(along);
    // The green channel points down the image, as does the bitangent.
    let bitangent = cross(normal, tangent) * v.tangent.w;
    let slope = sample.xy * material.finish.xy;
    return normalize(tangent * slope.x + bitangent * slope.y + normal * sample.z);
}

const TAPS: u32 = 24u;

// The change of depth on a surface with each step over a map. Surfaces that the light only grazes are cut off, where
// the depth would change without end.
fn slope_on(map: mat4x4f, flat: vec3f) -> vec2f {
    let along = vec3f(
        dot(flat, vec3f(map[0].x, map[1].x, map[2].x)),
        dot(flat, vec3f(map[0].y, map[1].y, map[2].y)),
        dot(flat, vec3f(map[0].z, map[1].z, map[2].z)),
    );
    let sides = vec2f(
        dot(vec3f(map[0].x, map[1].x, map[2].x), vec3f(map[0].x, map[1].x, map[2].x)),
        dot(vec3f(map[0].z, map[1].z, map[2].z), vec3f(map[0].z, map[1].z, map[2].z)),
    );
    let steepest = 8.0 * sqrt(sides.y / sides.x);
    return clamp(
        -along.xy / max(along.z, 1e-9) * (sides.y / sides.x),
        vec2f(-steepest),
        vec2f(steepest),
    );
}

// Where a point of a surface lies on a map. A texel holds the depth of its middle, which is off by the slope over half a
// texel. Moving the point off the surface by that much keeps it from shading itself.
fn on_map(cascade: u32, world: vec3f, flat: vec3f) -> vec3f {
    return (frame.cascades[cascade] * vec4f(world + flat * frame.cascade_texels[cascade], 1.0)).xyz;
}

// Share of the light that reaches a point in one cascade.
fn cascade_light(cascade: u32, world: vec3f, flat: vec3f) -> f32 {
    let radius =
        clamp(frame.counts.w / frame.cascade_texels[cascade], 1.5, 6.0) / frame.numbers.z;
    let at = on_map(cascade, world, flat);
    let slope = slope_on(frame.cascades[cascade], flat);
    var light = 0.0;
    for (var i = 0u; i < TAPS; i++) {
        // A sunflower: even cover of a disc without rows that the eye would find.
        let distance = sqrt((f32(i) + 0.5) / f32(TAPS)) * radius;
        let angle = f32(i) * 2.39996323;
        let step = distance * vec2f(cos(angle), sin(angle));
        let depth = at.z + dot(step, slope);
        light += textureSampleCompareLevel(shadow_map, shadow_sampler, at.xy + step, cascade, depth);
    }
    return light / f32(TAPS);
}

// The same in a map of the whole scene. Nothing keeps the light from what lies beyond it.
fn kept_light(world: vec3f, flat: vec3f) -> f32 {
    let at = on_map(0u, world, flat);
    if any(at.xy < vec2f(0.0)) || any(at.xy > vec2f(1.0)) {
        return 1.0;
    }
    let slope = slope_on(frame.cascades[0], flat);
    let aside = 0.5 * frame.counts.w / (frame.cascade_texels[0] * frame.numbers.z);
    var light = 0.0;
    for (var i = 0u; i < 4u; i++) {
        let step = (vec2f(vec2u(i & 1u, i >> 1u)) * 2.0 - 1.0) * aside;
        let depth = at.z + dot(step, slope);
        light += textureSampleCompareLevel(shadow_map, shadow_sampler, at.xy + step, 0, depth);
    }
    return light / 4.0;
}

// What is left of the light of the sun between the shadows of people. They fall on everything but people.
fn unshaded(v: Varying) -> f32 {
    if frame.kept.y == 0.0 || v.still != 1.0 {
        return 1.0;
    }
    let world = v.world;
    let here = vec3f(
        dot(shades.across.xyz, world),
        dot(shades.up.xyz, world),
        dot(shades.towards.xyz, world),
    );
    let cell = (here.xy - shades.cells.xy) * shades.cells.zw;
    if any(cell < vec2f(0.0)) || any(cell >= vec2f(f32(SHADE_CELLS))) {
        return 1.0;
    }
    let reach = shades.reach[u32(cell.y) * SHADE_CELLS + u32(cell.x)];
    var light = 1.0;
    for (var word = 0u; word < 4u; word++) {
        var left = reach[word];
        while left != 0u {
            let n = firstTrailingBit(left);
            left &= left - 1u;
            light *= shade_light(word * 32u + n, here);
        }
    }
    return light;
}

fn tap(n: u32) -> vec2f {
    let two = shades.taps[n / 2u];
    return select(two.xy, two.zw, (n & 1u) == 1u);
}

// How much of a point of a picture is covered.
fn pictured(number: f32, uv: vec2f) -> f32 {
    let tiles = shades.tiles;
    let tile = vec2f(number % tiles.w, floor(number / tiles.w));
    let at = (tile + clamp(uv, vec2f(tiles.z), vec2f(1.0 - tiles.z))) * tiles.xy;
    return textureSampleLevel(shade_pictures, mask_sampler, at, 0.0).r;
}

// What one of them leaves. It falls on what lies behind the middle of somebody.
fn shade_light(n: u32, here: vec3f) -> f32 {
    let strength = shades.list[n].strength;
    let picture = shades.list[n].picture;
    let sheet = shades.list[n].sheet;
    // From the upper left corner
    let uv = (here.xy - picture.xy) / picture.w * vec2f(0.5, -0.5) + 0.5;
    let on_sheet = (here.xy - sheet.xy) / sheet.zw * vec2f(0.5, -0.5) + 0.5;
    var light = 1.0;
    if here.z > picture.z {
        return light;
    }
    if strength.x > 0.0 && all(uv > vec2f(0.0)) && all(uv < vec2f(1.0)) {
        let blur = (1.0 - uv.y) * (1.0 - uv.y);
        var covered = pictured(strength.z, uv);
        for (var i = 0u; i < 4u; i++) {
            covered += pictured(strength.z, uv + tap(i) * blur);
        }
        light *= 1.0 - strength.x * covered / 5.0;
    }
    if strength.y > 0.0 && all(on_sheet > vec2f(0.0)) && all(on_sheet < vec2f(1.0)) {
        let blur = (1.0 - on_sheet.y) * (1.0 - on_sheet.y);
        var covered = textureSampleLevel(shade_sheet, mask_sampler, on_sheet, 0.0).r;
        for (var i = 0u; i < 4u; i++) {
            covered +=
                textureSampleLevel(shade_sheet, mask_sampler, on_sheet + tap(i) * blur, 0.0).a;
        }
        light *= 1.0 - strength.y * covered / 5.0;
    }
    return light;
}

// `flat` is the direction that the triangle itself faces.
fn shadow_light(world: vec3f, flat: vec3f) -> f32 {
    //& if covers_pixel && masks.made.z != 0.0 {
    //&     return opened.r;
    //& }
    //& return opened.r * sun_light(world, flat);
//& }
//&
//& fn sun_light(world: vec3f, flat: vec3f) -> f32 {
    if frame.kept.x != 0.0 {
        return kept_light(world, flat);
    }
    let depth = dot(world - frame.eye.xyz, frame.forward.xyz);
    let count = u32(frame.counts.z);
    var cascade = 0u;
    while cascade < count && depth > frame.cascade_ends[cascade] {
        cascade++;
    }
    if cascade == count {
        return 1.0;
    }
    let light = cascade_light(cascade, world, flat);
    // The last tenth of each cascade fades into the next, and of the last into no shadow.
    var start = 0.0;
    if cascade > 0u {
        start = frame.cascade_ends[cascade - 1u];
    }
    let end = frame.cascade_ends[cascade];
    let fade = clamp((depth - end) / ((end - start) * 0.1) + 1.0, 0.0, 1.0);
    if fade == 0.0 {
        return light;
    }
    var next = 1.0;
    if cascade + 1u < count {
        next = cascade_light(cascade + 1u, world, flat);
    }
    return mix(light, next, fade);
}

// Position on the sky map for a direction.
fn sky_position(d: vec3f) -> vec2f {
    let turn = frame.sky_strength.a;
    let x = d.x * cos(turn) + d.y * sin(turn);
    let y = d.y * cos(turn) - d.x * sin(turn);
    let up = clamp(d.z / max(length(d), 1e-6), -1.0, 1.0);
    // atan2 of two zeros is undefined, and any answer will do straight up.
    let heading = atan2(x, select(y, 1e-6, abs(x) + abs(y) < 1e-6));
    return vec2f(heading / (2.0 * PI) + 0.5, acos(up) / PI);
}

struct Lit {
    // Light with a known direction
    direct: vec3f,
    ambient: vec3f,
    alpha: f32,
}

// Leaves out what has less alpha than the material asks for, and anything not from `low` to `high`. What a
// point looks like in the light is up to the technique, which comes behind this file.
fn shade_part(v: Varying, low: f32, high: f32) -> Lit {
    //& look_up(v);
    let lit = technique(v);
    if lit.alpha < max(material.options.x, low) || lit.alpha >= high {
        discard;
    }
    return lit;
}

fn shade(v: Varying) -> Lit {
    return shade_part(v, 0.0, 1e9);
}

// How much thicker than above the fog is on the way from one height to another one.
fn thickness(low: vec3f, from_height: f32, to_height: f32) -> f32 {
    let ends = (low.x - vec2f(from_height, to_height)) * low.y;
    let inside = clamp(ends, vec2f(0.0), vec2f(1.0));
    // What has come together from the upper edge down to each end
    let sums = (ends - 0.5 * inside) * inside;
    let apart = ends.y - ends.x;
    let middle = clamp(0.5 * (ends.x + ends.y), 0.0, 1.0);
    let share = select((sums.y - sums.x) / apart, middle, abs(apart) < 1e-3);
    return 1.0 + low.z * share;
}

fn clearness(world: vec3f) -> f32 {
    let clear = exp(-frame.fog.a * distance(world, frame.eye.xyz));
    if frame.low_fog.z == 0.0 {
        return clear;
    }
    return pow(clear, thickness(frame.low_fog.xyz, frame.eye.z, world.z));
}

// What the picture holds for a colour: light, or its numbers.
fn held(light: vec3f) -> vec3f {
    if frame.ground.a == 0.0 {
        return light;
    }
    return pow(max(light, vec3f(0.0)), vec3f(1.0 / 2.2));
}

// The light that stands behind what the picture holds.
fn released(held: vec3f) -> vec3f {
    if frame.ground.a == 0.0 {
        return held;
    }
    return pow(max(held, vec3f(0.0)), vec3f(2.2));
}

fn away(depth: f32) -> f32 {
    return frame.depth.y / (depth + frame.depth.x);
}

// Metres from a point to what the picture has behind it, along the way that the camera looks. Less than 0 where that
// is in front.
fn room_behind(clip: vec4f) -> f32 {
    return away(textureLoad(behind_depth, vec2i(clip.xy), 0).r) - away(clip.z);
}

// Light that the picture has at a place, given in pixels, with a shift in shares of the picture.
fn seen_behind(clip: vec4f, shift: vec2f) -> vec3f {
    let size = vec2f(textureDimensions(behind));
    let place = clamp(clip.xy + shift * size, vec2f(0.0), size - 1.0);
    return released(textureLoad(behind, vec2i(place), 0).rgb);
}

// Light that the mirror has at a point of it, with a shift in shares of the picture.
fn seen_in_mirror(world: vec3f, shift: vec2f) -> vec3f {
    let clip = frame.mirror * vec4f(world, 1.0);
    let uv = vec2f(clip.x, -clip.y) / clip.w * 0.5 + 0.5 + shift;
    let edge = 0.5 / vec2f(textureDimensions(mirrored));
    return released(textureSampleLevel(mirrored, sky_sampler, clamp(uv, edge, 1.0 - edge), 0.0).rgb);
}

fn fogged(light: vec3f, clear: f32) -> vec3f {
    return mix(held(frame.fog.rgb), held(light), clear);
}

fn through_fog(v: Varying, lit: Lit) -> vec4f {
    return vec4f(fogged(lit.direct + lit.ambient, clearness(v.world)), lit.alpha);
}

@fragment fn plain(v: Varying) -> @location(0) vec4f {
    return through_fog(v, shade(v));
}

// The two halves of a surface that blends: what hides things behind it, and what does not.
@fragment fn thick(v: Varying) -> @location(0) vec4f {
    return through_fog(v, shade_part(v, 0.5, 1e9));
}

@fragment fn thin(v: Varying) -> @location(0) vec4f {
    return through_fog(v, shade_part(v, 0.0, 0.5));
}

@fragment fn layered(v: Varying) -> Layers {
    let lit = shade(v);
    let clear = clearness(v.world);
    var seen = lit.direct + lit.ambient;
    var ambient = vec4f(0.0);
    if frame.numbers.y != 0.0 {
        seen = lit.direct;
        ambient = vec4f(lit.ambient * clear, 1.0);
    }
    return Layers(
        vec4f(fogged(seen, clear), lit.alpha),
        ambient,
        vec4f(normalize(v.normal) * 0.5 + 0.5, min(v.still, 1.0)),
        motion(v.now, v.before),
    );
}

// Surfaces that add to or multiply what is behind them. Fog takes their effect away.
@fragment fn mixed(v: Varying) -> @location(0) vec4f {
    let clear = clearness(v.world);
    if material.options.w == 1.0 {
        let lit = shade(v);
        return vec4f(held(lit.direct + lit.ambient) * clear, lit.alpha);
    }
    if frame.ground.a != 0.0 {
        let lit = shade(v);
        return vec4f(mix(vec3f(1.0), held(lit.direct + lit.ambient), lit.alpha * clear), 1.0);
    }
    let texel = textureSample(base_map, surface_sampler, v.uv);
    let color = texel * v.color * material.color;
    return vec4f(mix(vec3f(1.0), color.rgb, color.a * clear), 1.0);
}

// What later passes want to know about a surface: where it faces, how it moves, and how far away it is.
struct Facts {
    @location(0) normal: vec4f,
    @location(1) motion: vec2f,
    @location(2) depth: f32,
}

fn facts_of(v: Varying) -> Facts {
    let normal = vec4f(normalize(v.normal) * 0.5 + 0.5, min(v.still, 1.0));
    return Facts(normal, motion(v.now, v.before), away(v.clip.z));
}

@fragment fn facts(v: Varying) -> Facts {
    return facts_of(v);
}

// For surfaces with holes, which only their technique knows.
@fragment fn facts_masked(v: Varying) -> Facts {
    _ = shade(v).alpha;
    return facts_of(v);
}

struct Backdrop {
    // At the far plane, so that everything is in front of it.
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
}

@vertex fn backdrop(@builtin(vertex_index) index: u32) -> Backdrop {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return Backdrop(vec4f(corner * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), corner);
}

fn backdrop_direction(uv: vec2f) -> vec3f {
    return frame.corner.xyz + frame.across.xyz * uv.x + frame.down.xyz * uv.y;
}

@fragment fn backdrop_plain(v: Backdrop) -> @location(0) vec4f {
    let uv = sky_position(backdrop_direction(v.uv));
    let color = textureSampleLevel(sky_map, sky_sampler, uv, 0.0).rgb * frame.sky_strength.rgb;
    return vec4f(held(color), 1.0);
}

@fragment fn backdrop_layered(v: Backdrop) -> Layers {
    let direction = backdrop_direction(v.uv);
    let uv = sky_position(direction);
    // The sky is too far away for the eye's own movement to matter.
    let now = (frame.steady * vec4f(direction, 0.0)).xyw;
    let before = (frame.steady_before * vec4f(direction, 0.0)).xyw;
    let color = textureSampleLevel(sky_map, sky_sampler, uv, 0.0).rgb * frame.sky_strength.rgb;
    return Layers(
        vec4f(held(color), 1.0),
        vec4f(0.0),
        vec4f(0.5, 0.5, 0.5, 1.0),
        motion(now, before),
    );
}

@fragment fn backdrop_facts(v: Backdrop) -> Facts {
    let direction = backdrop_direction(v.uv);
    let now = (frame.steady * vec4f(direction, 0.0)).xyw;
    let before = (frame.steady_before * vec4f(direction, 0.0)).xyw;
    return Facts(vec4f(0.5, 0.5, 0.5, 1.0), motion(now, before), 1e6);
}
