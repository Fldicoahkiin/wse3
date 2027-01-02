// Finds the parts that a view sees, and writes the draws of each batch. It is done for the eye, for each part of the
// shadow of the sun and for a mirror. Parts keep their order whatever the graphics card does first. So the same frame is
// always the same picture.

const LEVELS: u32 = 6u;
const EDGE: u32 = 8u;
// Words whose sums one group of workers finds
const BLOCK: u32 = 128u;

struct Settings {
    // World to clip space of the tiles
    view_projection: mat4x4f,
    // xy size of the picture in pixels, z 1 if there are tiles
    picture: vec4f,
    // x parts, y batches, z words for each round, w 0 for the first round and 1 for the second
    counts: vec4u,
    // For each size of tiles: x place of the first one, yz tiles across and down
    levels: array<vec4u, LEVELS>,
    // What lies behind one of them is not in the view
    planes: array<vec4f, 6>,
}

struct Room { center: vec4f, extent: vec4f }
struct Batch { first: u32, count: u32, indices: u32, pad: u32 }

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var<storage, read> rooms: array<Room>;
@group(0) @binding(2) var<storage, read> batches: array<Batch>;
@group(0) @binding(3) var<storage, read> tiles: array<f32>;
// x a bit for each of 32 parts that is drawn, y how many are drawn before them in the same block
@group(0) @binding(4) var<storage, read_write> words: array<vec2u>;
// How many are drawn before each block
@group(0) @binding(5) var<storage, read_write> blocks: array<u32>;
@group(0) @binding(6) var<storage, read_write> order: array<u32>;
@group(0) @binding(7) var<storage, read_write> numbers: array<u32>;

fn outside(room: Room) -> bool {
    for (var i = 0u; i < 6u; i++) {
        let plane = settings.planes[i];
        if dot(plane.xyz, room.center.xyz) + dot(abs(plane.xyz), room.extent.xyz) + plane.w < 0.0 {
            return true;
        }
    }
    return false;
}

// Decides on 32 parts.
@compute @workgroup_size(8) fn look(@builtin(global_invocation_id) id: vec3u) {
    let counts = settings.counts;
    if id.x >= counts.z {
        return;
    }
    let first = id.x * 32u;
    // The last word has fewer.
    let count = min(counts.x - min(first, counts.x), 32u);
    var left = select((1u << (count % 32u)) - 1u, 0xffffffffu, count == 32u);
    if counts.w == 1u {
        left &= ~words[id.x].x;
    }
    var seen = 0u;
    while left != 0u {
        let i = firstTrailingBit(left);
        left &= left - 1u;
        let room = rooms[first + i];
        if !outside(room) && !hidden(room.center.xyz, room.extent.xyz) {
            seen |= 1u << i;
        }
    }
    words[counts.w * counts.z + id.x] = vec2u(seen, countOneBits(seen));
}

// Turns the number in each word of a block into the sum of those before it in the block.
@compute @workgroup_size(1) fn sum(@builtin(global_invocation_id) id: vec3u) {
    let counts = settings.counts;
    let first = id.x * BLOCK;
    if first >= counts.z {
        return;
    }
    var total = 0u;
    for (var i = first; i < min(first + BLOCK, counts.z); i++) {
        let at = counts.w * counts.z + i;
        let own = words[at].y;
        words[at].y = total;
        total += own;
    }
    blocks[id.x] = total;
}

// The same for the blocks.
@compute @workgroup_size(1) fn sum_blocks() {
    var total = 0u;
    for (var i = 0u; i < (settings.counts.z + BLOCK - 1u) / BLOCK; i++) {
        let own = blocks[i];
        blocks[i] = total;
        total += own;
    }
}

// Lists 32 parts.
@compute @workgroup_size(16) fn write_order(@builtin(global_invocation_id) id: vec3u) {
    let counts = settings.counts;
    if id.x >= counts.z {
        return;
    }
    let word = words[counts.w * counts.z + id.x];
    var at = counts.w * counts.x + blocks[id.x / BLOCK] + word.y;
    for (var i = 0u; i < 32u; i++) {
        if ((word.x >> i) & 1u) == 1u {
            order[at] = id.x * 32u + i;
            at++;
        }
    }
}

// Parts that are drawn before one.
fn before(index: u32) -> u32 {
    let counts = settings.counts;
    let at = index / 32u;
    let word = words[counts.w * counts.z + at];
    return blocks[at / BLOCK] + word.y + countOneBits(word.x & ((1u << (index % 32u)) - 1u));
}

// Writes the numbers of a batch: indices, instances, first index, first vertex, first instance.
@compute @workgroup_size(16) fn write_numbers(@builtin(global_invocation_id) id: vec3u) {
    let counts = settings.counts;
    if id.x >= counts.y {
        return;
    }
    let batch = batches[id.x];
    let first = before(batch.first);
    let at = (counts.w * counts.y + id.x) * 5u;
    numbers[at] = batch.indices;
    numbers[at + 1u] = before(batch.first + batch.count) - first;
    numbers[at + 2u] = 0u;
    numbers[at + 3u] = 0u;
    numbers[at + 4u] = counts.w * counts.x + first;
}

