// What the techniques of the original have in common.
//
// Lines that begin with a slash, a slash and an ampersand are for frames with visuals, see `scene.wgsl`.
//
// The rules are those of `mbsrc.fx`, the shaders that TaleWorlds gives to authors of modules, in the edition of
// Viking Conquest. They count light in numbers of their own: a white surface that faces a light of 1 shows 1.

// Colours in textures and on the screen are numbers to the power of 1 / 2.2.
fn decoded(color: vec3f) -> vec3f {
    return pow(max(color, vec3f(0.0)), vec3f(2.2));
}

fn encoded(color: vec3f) -> vec3f {
    return pow(max(color, vec3f(0.0)), vec3f(1.0 / 2.2));
}

fn picture(uv: vec2f) -> vec4f {
    return textureSample(base_map, surface_sampler, uv);
}

// The second colour texture, and the one that shows what is around.
fn second_picture(uv: vec2f) -> vec4f {
    return textureSample(cover_base_0, surface_sampler, uv);
}

fn surroundings(uv: vec2f) -> vec4f {
    return textureSample(cover_base_1, surface_sampler, uv);
}

// A normal map in red, green and blue, on the surface that the mesh has.
fn bumps(v: Varying) -> vec3f {
    return surface_normal(v, textureSample(normal_map, surface_sampler, v.uv).rgb);
}

// One with x in alpha and y in green.
fn packed_bumps(v: Varying) -> vec3f {
    let texel = textureSample(normal_map, surface_sampler, v.uv);
    let slope = texel.ag * 2.0 - 1.0;
    let up = sqrt(max(1.0 - dot(slope, slope), 0.0));
    return surface_normal(v, vec3f(texel.ag, up * 0.5 + 0.5));
}

fn eye_from(v: Varying) -> vec3f {
    return normalize(frame.eye.xyz - v.world);
}

// Share of the sun that neither the scene nor anybody in it keeps away.
fn open_to_sun(v: Varying) -> f32 {
    if frame.counts.y < 0.0 || material.limits.z == 0.0 {
        return 1.0;
    }
    return open_to_scene(v) * unshaded(v);
}

// The same without the shadows of people, which lie on the ground below plants.
fn open_to_scene(v: Varying) -> f32 {
    if frame.counts.y < 0.0 || material.limits.z == 0.0 {
        return 1.0;
    }
    let plane = normalize(cross(dpdx(v.world), dpdy(v.world)));
    let flat = select(plane, -plane, dot(plane, v.normal) < 0.0);
    return shadow_light(v.world, flat);
}

struct Sun {
    // Towards it
    at: vec3f,
    color: vec3f,
}

// The first light without a place is the sun, and the second one shines from the sky. In rooms there is none.
fn sun() -> Sun {
    if frame.counts.x > 0.0 && lights[0].place.w == 0.0 {
        return Sun(normalize(lights[0].place.xyz), lights[0].color.rgb / PI);
    }
    return Sun(vec3f(0.0, 0.0, 1.0), vec3f(0.0));
}

fn from_sky(normal: vec3f) -> vec3f {
    if frame.counts.x > 1.0 && lights[1].place.w == 0.0 {
        let share = saturate(dot(normal, normalize(lights[1].place.xyz)));
        //& if masks.made.x != 0.0 {
        //&     return share * lights[1].color.rgb / PI * opened.g;
        //& }
        return share * lights[1].color.rgb / PI;
    }
    return vec3f(0.0);
}

// Ambient light that is the same on all sides.
fn ambient_flat() -> vec3f {
    //& if masks.made.x != 0.0 {
    //&     return frame.sky.rgb * opened.g;
    //& }
    return frame.sky.rgb;
}

// Ambient light from above, and from the ground as far as the sun shines on it.
fn ambient_round(normal: vec3f, open: f32) -> vec3f {
    //& if masks.made.x != 0.0 {
    //&     return mix(frame.ground.rgb * open, frame.sky.rgb, (normal.z + 1.0) * 0.5) * opened.g;
    //& }
    return mix(frame.ground.rgb * open, frame.sky.rgb, (normal.z + 1.0) * 0.5);
}

struct Beam {
    // Towards it
    at: vec3f,
    // Its colour, by the square of the distance
    color: vec3f,
    near: f32,
}

// A lamp that shines on this surface. `n` counts all lights.
fn beam(v: Varying, n: u32) -> Beam {
    let light = lights[n];
    if light.place.w == 0.0 || v.light != EVERY_LIGHT && v.light != n {
        return Beam(vec3f(0.0, 0.0, 1.0), vec3f(0.0), 0.0);
    }
    let way = light.place.xyz - v.world;
    let square = max(dot(way, way), 1e-4);
    // Nothing is seen of it any more where it ends.
    let far = saturate(1.0 - square / (light.color.a * light.color.a));
    let near = select(1.0 / square, 0.0, far == 0.0);
    //& if near > 0.0 {
    //&     return Beam(way / sqrt(square), light.color.rgb / PI, near * lamp_light(n, v.world));
    //& }
    return Beam(way / sqrt(square), light.color.rgb / PI, near);
}

// All lamps on a surface that scatters light.
fn from_lamps(v: Varying, normal: vec3f) -> vec3f {
    var sum = vec3f(0.0);
    for (var n = 0u; n < u32(frame.counts.x); n++) {
        let lamp = beam(v, n);
        sum += saturate(dot(normal, lamp.at)) * lamp.near * lamp.color;
    }
    return sum;
}

// The same for skin, which light also reaches from the side.
fn soft(normal: vec3f, at: vec3f) -> f32 {
    let facing = dot(normal, at);
    return saturate(max(0.2 * (facing + 0.9), facing));
}

fn softly_from_lamps(v: Varying, normal: vec3f) -> vec3f {
    var sum = vec3f(0.0);
    for (var n = 0u; n < u32(frame.counts.x); n++) {
        let lamp = beam(v, n);
        sum += soft(normal, lamp.at) * min(lamp.near, 1.0) * lamp.color;
    }
    return sum;
}

fn gleam(normal: vec3f, eye: vec3f, at: vec3f) -> f32 {
    return pow(max(dot(normalize(eye + at), normal), 1e-6), max(material.gloss.a, 1e-3));
}

fn gleam_of_lamps(v: Varying, normal: vec3f, eye: vec3f) -> vec3f {
    var sum = vec3f(0.0);
    for (var n = 0u; n < u32(frame.counts.x); n++) {
        let lamp = beam(v, n);
        if lamp.near > 0.0 {
            sum += gleam(normal, eye, lamp.at) * lamp.near * lamp.color;
        }
    }
    return sum;
}

// Rough ground and walls are brightest for who looks along them.
fn by_angle(v: Varying) -> f32 {
    let aside = 1.0 - saturate(dot(eye_from(v), normalize(v.normal)));
    return max(0.6, aside * aside + 0.1);
}

// In rooms, without a sun, no more than twice as bright as white.
fn within_reach(light: vec3f) -> vec3f {
    return select(light, min(light, vec3f(2.0)), frame.counts.y < 0.0);
}

// Highlights along threads, as on hair and silk: a narrow one and a wide one, which a texture breaks up. Alpha of
// the second texture moves them. Kajiya and Kay, "Rendering Fur with Three Dimensional Textures", 1989.
fn sheen(v: Varying, normal: vec3f, at: vec3f, eye: vec3f) -> vec3f {
    let shift = second_picture(v.uv).a;
    let threads = cross(normal, normalize(v.tangent.xyz)) * v.tangent.w;
    let middle = normalize(at + eye);
    let one = dot(normalize(threads + (shift - 0.362) * normal), middle);
    let two = dot(normalize(threads + (shift - 0.246) * normal), middle);
    let narrow = pow(max(1.0 - one * one, 1e-6), 89.6);
    let wide = pow(max(1.0 - two * two, 1e-6), 11.2) * second_picture(v.uv * 10.0).a;
    let sum = vec3f(0.9, 1.0, 1.0) * 0.889 * narrow + vec3f(1.0, 0.9, 1.0) * 0.7326 * wide;
    return sum * saturate(1.75 * dot(normal, at) + 0.25);
}
