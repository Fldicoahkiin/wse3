// The technique for everything that brings none of its own: surfaces that scatter and mirror light by physical
// rules, with roughness and metal. Models of plugins have it.
//
// Lines that begin with a slash, a slash and an at sign are for surfaces that have a function of an author.

//@ // Which way a surface faces that has been moved by a height, from how the height changes over the
//@ // picture. Mikkelsen, "Bump Mapping Unparametrized Surfaces on the GPU", 2010.
//@ fn swollen(world: vec3f, normal: vec3f, height: f32) -> vec3f {
//@     let across = dpdx(world);
//@     let down = dpdy(world);
//@     let right = cross(down, normal);
//@     let up = cross(normal, across);
//@     let size = dot(across, right);
//@     let slope = sign(size) * (dpdx(height) * right + dpdy(height) * up);
//@     let tilted = abs(size) * normal - slope;
//@     return select(normal, normalize(tilted), dot(tilted, tilted) > 1e-30);
//@ }

// Ambient light on a diffuse surface, as the radiance a white one would show.
fn ambient_diffuse(normal: vec3f) -> vec3f {
    var light = mix(frame.ground.rgb, frame.sky.rgb, normal.z * 0.5 + 0.5);
    if frame.switches.z != 0.0 {
        let uv = sky_position(normal);
        let sky = textureSampleLevel(sky_light, sky_sampler, uv, SKY_LAYERS, 0.0).rgb;
        light += sky * frame.sky_radiance.rgb;
    }
    return light;
}

// Ambient light from around a direction, blurred by roughness.
fn ambient_specular(d: vec3f, roughness: f32) -> vec3f {
    let width = max(roughness * roughness, 0.02);
    var light = mix(frame.ground.rgb, frame.sky.rgb, smoothstep(-width, width, d.z));
    if frame.switches.z != 0.0 {
        let uv = sky_position(d);
        let layer = roughness * f32(SKY_LAYERS - 1);
        let below = i32(layer);
        let above = min(below + 1, SKY_LAYERS - 1);
        let a = textureSampleLevel(sky_light, sky_sampler, uv, below, 0.0).rgb;
        let b = textureSampleLevel(sky_light, sky_sampler, uv, above, 0.0).rgb;
        light += mix(a, b, fract(layer)) * frame.sky_radiance.rgb;
    }
    return light;
}

// Share of ambient light that a surface reflects towards the eye: x for each unit of reflectance,
// y on top of that. A fit published by Brian Karis, "Physically Based Shading on Mobile".
fn ambient_reflectance(roughness: f32, facing: f32) -> vec2f {
    let r = roughness * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * facing)) * r.x + r.y;
    return vec2f(-1.04, 1.04) * a + r.zw;
}

// The Cook-Torrance highlight with the GGX distribution, Smith's height-correlated masking and
// Schlick's Fresnel term. rgb highlight, a what is left for diffuse.
fn highlight(normal: vec3f, eye: vec3f, light: vec3f, reflectance: vec3f, roughness: f32) -> vec4f {
    let middle = normalize(eye + light);
    let nl = clamp(dot(normal, light), 0.0, 1.0);
    let nv = max(dot(normal, eye), 1e-3);
    let nh = clamp(dot(normal, middle), 0.0, 1.0);
    let vh = clamp(dot(eye, middle), 0.0, 1.0);
    let alpha = roughness * roughness;
    let square = alpha * alpha;
    let d = nh * nh * (square - 1.0) + 1.0;
    let distribution = square / (PI * d * d);
    let masking = 0.5 / (nl * sqrt(nv * nv * (1.0 - square) + square)
        + nv * sqrt(nl * nl * (1.0 - square) + square));
    let rise = pow(1.0 - vh, 5.0);
    // Nothing real reflects less than 2 % straight on, so less stands for a cavity.
    let edge = clamp(50.0 * max(reflectance.r, max(reflectance.g, reflectance.b)), 0.0, 1.0);
    let fresnel = reflectance + (edge - reflectance) * rise;
    let most = max(fresnel.r, max(fresnel.g, fresnel.b));
    return vec4f(fresnel * distribution * masking, 1.0 - most);
}

fn technique(v: Varying) -> Lit {
    let from_textures = texels(v.uv);
    let texel = from_textures.color;
    let shine = textureSample(specular_map, surface_sampler, v.uv);
    var normal = surface_normal(v, from_textures.normal);
    let plane = normalize(cross(dpdx(v.world), dpdy(v.world)));
    let flat = select(plane, -plane, dot(plane, v.normal) < 0.0);
    var color = texel * v.color;
    let eye = normalize(frame.eye.xyz - v.world);
    var wanted = material.reflectance.rgb * shine.rgb;
    if material.metal.a != 0.0 {
        let metal = material.metal.rgb * shine.rgb * v.color.rgb;
        wanted = mix(material.reflectance.rgb, metal, material.metal.a * shine.a);
    }
    var roughness = material.reflectance.a;
    if material.finish.z >= 0.0 {
        let share = material.finish.z * shine.b;
        wanted = mix(material.reflectance.rgb, color.rgb, share);
        // Without highlights metal keeps its colour, or it would be black.
        color = vec4f(color.rgb * (1.0 - share * frame.switches.y), color.a);
        roughness *= shine.g;
    } else if material.finish.z < -1.0 {
        roughness = 1.0 - (1.0 - roughness) * shine.a;
    }
    roughness = max(roughness, 0.045);
    // Whether it glows and what keeps ambient light out is the same for a whole material.
    var emission = material.emission.rgb;
    if dot(emission, emission) != 0.0 {
        emission *= textureSample(emission_map, surface_sampler, v.uv).rgb;
    }
    var open = 1.0;
    if material.finish.w != 0.0 {
        open = mix(1.0, textureSample(occlusion_map, surface_sampler, v.uv).r, material.finish.w);
    }
    let most = max(wanted.r, max(wanted.g, wanted.b));
    // Scaled as a whole, so that the colour stays.
    var reflectance = wanted * min(material.limits.x / max(most, 1e-6), 1.0);
    //@ load_now(v.values);
    //@ let smooth_normal = normalize(v.normal);
    //@ let rest_normal = normalize(v.rest_normal);
    //@ if DISPLACES {
    //@     let here = Vertex(v.rest, rest_normal, v.world, smooth_normal, v.uv, v.color);
    //@     normal = swollen(v.world, normal, dot(moved(here), smooth_normal));
    //@ }
    //@ let from_model = Surface(color.rgb, color.a, normal, roughness, reflectance, emission);
    //@ let made = author_surface(Point(
    //@     v.rest, rest_normal, v.world, smooth_normal, v.uv, v.color, eye, from_model,
    //@ ));
    //@ // What is no number becomes black, and nothing is brighter than a target can hold.
    //@ color = vec4f(clamp(made.color, vec3f(0.0), vec3f(1e4)), clamp(made.alpha, 0.0, 1.0));
    //@ let length_of_normal = dot(made.normal, made.normal);
    //@ let usable = length_of_normal > 1e-12 && length_of_normal < 1e12;
    //@ normal = select(normal, made.normal * inverseSqrt(max(length_of_normal, 1e-12)), usable);
    //@ roughness = clamp(made.roughness, 0.045, 1.0);
    //@ reflectance = clamp(made.reflectance, vec3f(0.0), vec3f(1.0));
    //@ emission = clamp(made.emission, vec3f(0.0), vec3f(1e4));
    if material.options.z == 0.0 {
        return Lit(color.rgb + emission, vec3f(0.0), color.a);
    }
    // What adds its colour is no surface that mirrors, so black adds nothing.
    let shiny = frame.switches.y != 0.0 && material.options.w == 0.0;
    var direct = vec3f(0.0);
    var ambient = color.rgb * ambient_diffuse(normal);
    if shiny {
        let nv = clamp(dot(normal, eye), 0.0, 1.0);
        let fit = ambient_reflectance(roughness, nv);
        let edge = clamp(50.0 * max(reflectance.r, max(reflectance.g, reflectance.b)), 0.0, 1.0);
        let mirrored = clamp(reflectance * fit.x + edge * fit.y, vec3f(0.0), vec3f(1.0));
        let rest = 1.0 - max(mirrored.r, max(mirrored.g, mirrored.b));
        ambient = ambient * rest + mirrored * ambient_specular(reflect(-eye, normal), roughness);
    }
    for (var i = 0u; i < u32(frame.counts.x); i++) {
        let light = lights[i];
        if light.place.w != 0.0 && v.light != EVERY_LIGHT && v.light != i {
            continue;
        }
        let offset = light.place.xyz - v.world * light.place.w;
        let square = max(dot(offset, offset), 1e-4);
        let towards = offset / sqrt(square);
        let cosine = max(dot(normal, towards), 0.0);
        if cosine == 0.0 {
            continue;
        }
        var strength = cosine;
        if light.place.w != 0.0 {
            // Inverse square, windowed so that it reaches zero at the range.
            let reach = square / max(light.color.a * light.color.a, 1e-4);
            let window = clamp(1.0 - reach * reach, 0.0, 1.0);
            strength *= window * window / square;
        }
        if f32(i) == frame.counts.y && material.limits.z != 0.0 {
            strength *= shadow_light(v.world, flat) * unshaded(v);
        }
        //& if light.place.w != 0.0 {
        //&     strength *= lamp_light(i, v.world);
        //& }
        if shiny {
            let gloss = highlight(normal, eye, towards, reflectance, roughness);
            direct += (color.rgb / PI * gloss.a + gloss.rgb) * light.color.rgb * strength;
        } else {
            direct += color.rgb / PI * light.color.rgb * strength;
        }
    }
    //& open *= opened.g;
    return Lit(direct + emission, ambient * open, color.a);
}
