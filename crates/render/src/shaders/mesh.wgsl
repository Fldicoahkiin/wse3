// What the scene and shadow passes share: instances, joints, materials and vertices.

// Row-major affine transform. The fourth component of each row is the translation.
struct Affine { x: vec4f, y: vec4f, z: vec4f }

struct Instance {
    place: Affine,
    color: vec4f,
    uv_offset: vec2f,
    first_joint: u32,
    // The one point light that shines on it, or EVERY_LIGHT
    light: u32,
}

struct Material {
    color: vec4f,
    // rgb reflectance straight on, a roughness
    reflectance: vec4f,
    // x alpha cutoff, y 1 with a normal map, z 1 with light, w 1 to add to what is behind
    options: vec4f,
    // x most that any colour is reflected, y alpha cutoff for shadows, z 1 to receive the shadow
    // of others
    limits: vec4f,
    // For each surface that covers this one: rgb colour, a repeats of its textures
    cover: array<vec4f, 3>,
    // xyz 1 for each of them with a normal map, w 1 with a cover
    cover_options: vec4f,
    // From texture coordinates to the mask: xy factor, zw added
    cover_place: vec4f,
    // rgb reflectance of the part that is metal, a its share of the surface
    metal: vec4f,
    // xy factors of the slopes of the normal map, w how much the occlusion map counts. z is the share
    // that is metal if the specular map holds roughness and metal, -1 if it holds reflectance alone, and
    // -2 if there is gloss in its alpha
    finish: vec4f,
    // rgb light that it gives off
    emission: vec4f,
    // For techniques that know no physical units: rgb colour of the highlight, a the power that makes it narrow
    gloss: vec4f,
}

@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var base_map: texture_2d<f32>;
@group(1) @binding(2) var normal_map: texture_2d<f32>;
@group(1) @binding(3) var specular_map: texture_2d<f32>;
@group(1) @binding(4) var surface_sampler: sampler;
// Shares of the three surfaces in rgb.
@group(1) @binding(5) var cover_mask: texture_2d<f32>;
@group(1) @binding(6) var mask_sampler: sampler;
@group(1) @binding(7) var cover_base_0: texture_2d<f32>;
@group(1) @binding(8) var cover_base_1: texture_2d<f32>;
@group(1) @binding(9) var cover_base_2: texture_2d<f32>;
@group(1) @binding(10) var cover_normal_0: texture_2d<f32>;
@group(1) @binding(11) var cover_normal_1: texture_2d<f32>;
@group(1) @binding(12) var cover_normal_2: texture_2d<f32>;
@group(1) @binding(13) var occlusion_map: texture_2d<f32>;
@group(1) @binding(14) var emission_map: texture_2d<f32>;

// In place of the first joint, for what has none. The second one is for what somebody wears or holds.
const RIGID: u32 = 0xffffffffu;
const ON_SOMEBODY: u32 = 0xfffffffeu;
const EVERY_LIGHT: u32 = 0xffffffffu;
const PI: f32 = 3.14159265;

struct Corner {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) tangent: vec4f,
    @location(3) uv: vec2f,
    @location(4) color: vec4f,
    @location(5) joint: vec4u,
    @location(6) weight: vec4f,
    // Per instance. Instance indices from the API differ in whether they include the
    // first instance, so the index comes from a vertex stream instead.
    @location(7) instance: u32,
}

fn linear(c: vec3f) -> vec3f {
    let low = c / 12.92;
    let high = pow(abs(c + 0.055) / 1.055, vec3f(2.4));
    return select(high, low, c <= vec3f(0.04045));
}

fn point(m: Affine, p: vec3f) -> vec3f {
    let v = vec4f(p, 1.0);
    return vec3f(dot(m.x, v), dot(m.y, v), dot(m.z, v));
}

fn direction(m: Affine, d: vec3f) -> vec3f {
    return vec3f(dot(m.x.xyz, d), dot(m.y.xyz, d), dot(m.z.xyz, d));
}

// Where a normal points after a transform. What stretches a surface tilts its normal the other way,
// so this takes the cofactors, which also keep it on its side of a mirrored surface.
fn upright(m: Affine, normal: vec3f) -> vec3f {
    let sizes = vec3f(
        dot(m.x.xyz, m.x.xyz),
        dot(m.y.xyz, m.y.xyz),
        dot(m.z.xyz, m.z.xyz),
    );
    let skew = abs(vec3f(dot(m.x.xyz, m.y.xyz), dot(m.y.xyz, m.z.xyz), dot(m.z.xyz, m.x.xyz)));
    let stretch = max(sizes.x, max(sizes.y, sizes.z)) - min(sizes.x, min(sizes.y, sizes.z));
    if skew.x + skew.y + skew.z + stretch < 0.001 * sizes.x {
        // Turned, and as large along every axis, as nearly everything is.
        return direction(m, normal);
    }
    let x = cross(m.y.xyz, m.z.xyz);
    let y = cross(m.z.xyz, m.x.xyz);
    let z = cross(m.x.xyz, m.y.xyz);
    let side = select(1.0, -1.0, dot(m.x.xyz, x) < 0.0);
    return vec3f(dot(x, normal), dot(y, normal), dot(z, normal)) * side;
}

fn weighted(a: Affine, b: Affine, c: Affine, d: Affine, weight: vec4f) -> Affine {
    return Affine(
        a.x * weight.x + b.x * weight.y + c.x * weight.z + d.x * weight.w,
        a.y * weight.x + b.y * weight.y + c.y * weight.z + d.y * weight.w,
        a.z * weight.x + b.z * weight.y + c.z * weight.z + d.z * weight.w,
    );
}
