// Empties the place of a picture of somebody among those of all others.

struct Tile {
    view_projection: mat4x4f,
    // In clip space: its middle, and half of its width and height
    place: vec4f,
}

@group(0) @binding(0) var<uniform> tile: Tile;

@vertex fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    // Two triangles
    let corner = vec2u(index % 3u % 2u, index % 3u / 2u) ^ vec2u(index / 3u);
    return vec4f(tile.place.xy + (vec2f(corner) * 2.0 - 1.0) * tile.place.zw, 0.0, 1.0);
}

@fragment fn clear() -> @location(0) vec4f {
    return vec4f(0.0);
}
