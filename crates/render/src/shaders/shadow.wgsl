// Depth of the scene as seen by a light, and the pictures of people for their own shadows.

struct Cascade {
    view_projection: mat4x4f,
}

@group(0) @binding(0) var<uniform> cascade: Cascade;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> joints: array<Affine>;

struct Varying {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) alpha: f32,
    //@ @location(2) rest: vec3f,
    //@ @location(3) rest_normal: vec3f,
    //@ @location(4) world: vec3f,
    //@ @location(5) normal: vec3f,
    //@ @location(6) color: vec4f,
    //@ @location(7) @interpolate(flat) values: u32,
}

@vertex fn vertex(v: Corner) -> Varying {
    let instance = instances[v.instance];
    var position = v.position;
    //@ var normal = v.normal;
    if instance.first_joint < ON_SOMEBODY {
        let at = v.joint + instance.first_joint;
        let skin = weighted(joints[at.x], joints[at.y], joints[at.z], joints[at.w], v.weight);
        position = point(skin, position);
        //@ normal = direction(skin, normal);
    }
    var world = point(instance.place, position);
    //@ let first = value_places[v.instance];
    //@ let corner = vec4f(linear(v.color.rgb), v.color.a) * instance.color;
    //@ let rest_normal = normalize(v.normal);
    //@ let faces = normalize(upright(instance.place, normal));
    //@ let uv = v.uv + instance.uv_offset;
    //@ load_now(first);
    //@ world += moved(Vertex(v.position, rest_normal, world, faces, uv, corner));
    return Varying(
        cascade.view_projection * vec4f(world, 1.0),
        v.uv + instance.uv_offset,
        v.color.a * instance.color.a * material.color.a,
        //@ v.position,
        //@ rest_normal,
        //@ world,
        //@ faces,
        //@ corner * material.color,
        //@ first,
    );
}

// Leaves out the holes of a surface.
fn cut_out(v: Varying) {
    let texel = textureSample(base_map, surface_sampler, v.uv);
    var alpha = texel.a * v.alpha;
    //@ if HOLES {
    //@     load_now(v.values);
    //@     let normal = normalize(v.normal);
    //@     let from_model =
    //@         Surface(texel.rgb * v.color.rgb, alpha, normal, 1.0, vec3f(0.04), vec3f(0.0));
    //@     alpha = author_surface(Point(
    //@         v.rest, normalize(v.rest_normal), v.world, normal, v.uv, v.color, normal, from_model,
    //@     )).alpha;
    //@ }
    if alpha < material.limits.y {
        discard;
    }
}

@fragment fn masked(v: Varying) {
    cut_out(v);
}

@fragment fn covered() -> @location(0) vec4f {
    return vec4f(1.0);
}

@fragment fn covered_masked(v: Varying) -> @location(0) vec4f {
    cut_out(v);
    return vec4f(1.0);
}
