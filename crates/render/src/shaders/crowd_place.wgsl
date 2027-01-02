// Puts each part that is drawn where it belongs. What becomes of it stands in the order of the list.

@group(0) @binding(2) var<storage, read> parts: array<Part>;
@group(0) @binding(3) var<storage, read> joints: array<Affine>;
@group(0) @binding(4) var<storage, read> joints_before: array<Affine>;
@group(0) @binding(5) var<storage, read> reaches: array<Reach>;
@group(0) @binding(6) var<storage, read_write> instances: array<Instance>;
@group(0) @binding(7) var<storage, read_write> places_before: array<Affine>;
@group(0) @binding(8) var<storage, read_write> rooms: array<Room>;
@group(0) @binding(9) var<storage, read> list: array<u32>;

fn place_of(part: Part, member: Member) -> Affine {
    if part.joint == NONE {
        return member.place;
    }
    return times(member.place, times(joints[member.first_joint + part.joint], part.offset));
}

// Where it was in the frame before.
fn place_before_of(part: Part, member: Member) -> Affine {
    if part.joint == NONE {
        return member.place_before;
    }
    let joint = joints_before[member.first_joint + part.joint];
    return times(member.place_before, times(joint, part.offset));
}

// The most that a transform makes anything longer. Exact for turns and scaling along the axes, and too much for
// anything that skews.
fn growth(m: Affine) -> f32 {
    let diagonal = m.x * m.x + m.y * m.y + m.z * m.z;
    let beside = abs(m.x * m.x.yzxw + m.y * m.y.yzxw + m.z * m.z.yzxw);
    let sums = diagonal.xyz + beside.xyz + beside.zxy;
    return sqrt(max(sums.x, max(sums.y, sums.z)));
}

@compute @workgroup_size(32) fn place(@builtin(global_invocation_id) id: vec3u) {
    let at = id.x;
    if at >= settings.counts.y {
        return;
    }
    let part = parts[list[at]];
    let member = members[part.member];
    let bends = part.reach_count != 0u;
    let here = place_of(part, member);
    instances[at] = Instance(
        here,
        part.color,
        part.uv_offset,
        select(ON_SOMEBODY, member.first_joint, bends),
        EVERY_LIGHT,
    );
    places_before[at] = place_before_of(part, member);
    if !bends {
        let radius = part.sphere.w * growth(here);
        rooms[at] = Room(vec4f(point(here, part.sphere.xyz), 0.0), vec4f(radius));
        return;
    }
    // A blended vertex lies between the places its joints would move it to.
    let grown = growth(here);
    var low = vec3f(1e30);
    var high = vec3f(-1e30);
    for (var i = part.reach; i < part.reach + part.reach_count; i++) {
        let reach = reaches[i];
        let joint = joints[member.first_joint + reach.joint];
        let center = point(here, point(joint, reach.center));
        let radius = reach.radius * growth(joint) * grown;
        low = min(low, center - radius);
        high = max(high, center + radius);
    }
    rooms[at] = Room(vec4f((low + high) * 0.5, 0.0), vec4f((high - low) * 0.5, 0.0));
}
