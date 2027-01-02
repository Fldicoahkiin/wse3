// Puts many people together whom others move: blends their poses, and puts everything that they wear and hold where it
// belongs.

// Row-major affine transform. The fourth component of each row is the translation.
struct Affine { x: vec4f, y: vec4f, z: vec4f }

struct Settings {
    // x members, y parts that are drawn, z pieces of news about parts, w pieces of news about poses
    counts: vec4u,
    // x joints that each member has room for
    sizes: vec4u,
}

struct Member {
    place: Affine,
    place_before: Affine,
    // Where its joints begin, and how many there are. None if nobody is there.
    first_joint: u32,
    joints: u32,
    // The poses between which it is, by their places in `poses`, each as wide as the room for joints
    poses: vec2u,
    // How far it is from the one to the other
    share: f32,
    // Where the matrices from the space of the model at rest to that of each bone begin
    rest: u32,
    // 1 if it was not in the picture before
    is_new: u32,
    pad: u32,
}

// A mesh that a member wears or holds, at one level of detail.
struct Part {
    // Where it is, as seen from the skeleton at rest
    offset: Affine,
    color: vec4f,
    // Around the mesh: xyz middle, w radius
    sphere: vec4f,
    uv_offset: vec2f,
    member: u32,
    // The joint that it hangs from, or NONE for the whole skeleton
    joint: u32,
    // Spheres around what each joint moves, for a mesh that bends. No count for one that does not
    reach: u32,
    reach_count: u32,
    pad_a: u32,
    pad_b: u32,
}

struct Reach {
    center: vec3f,
    radius: f32,
    joint: u32,
    pad_a: u32,
    pad_b: u32,
    pad_c: u32,
}

struct Instance {
    place: Affine,
    color: vec4f,
    uv_offset: vec2f,
    first_joint: u32,
    light: u32,
}

// What a part takes up
struct Room { center: vec4f, extent: vec4f }

struct PartNews { part: Part, slot: u32, pad_a: u32, pad_b: u32, pad_c: u32 }
// Where a pose goes to, and where its bones begin and how many there are
struct PoseNews { slot: u32, first: u32, count: u32, pad: u32 }

const NONE: u32 = 0xffffffffu;
const ON_SOMEBODY: u32 = 0xfffffffeu;
const EVERY_LIGHT: u32 = 0xffffffffu;

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var<storage, read> members: array<Member>;

fn times(a: Affine, b: Affine) -> Affine {
    return Affine(row(a.x, b), row(a.y, b), row(a.z, b));
}

fn row(a: vec4f, b: Affine) -> vec4f {
    return b.x * a.x + b.y * a.y + b.z * a.z + vec4f(0.0, 0.0, 0.0, a.w);
}

fn point(m: Affine, p: vec3f) -> vec3f {
    let v = vec4f(p, 1.0);
    return vec3f(dot(m.x, v), dot(m.y, v), dot(m.z, v));
}
