// Draws the drops on a pane into its map, and what is behind the glass back into the scene.

struct Drop {
    @builtin(position) clip: vec4f,
    // From -1 to 1 across the drop and along it.
    @location(0) place: vec2f,
    // The way along it, in texture coordinates.
    @location(1) @interpolate(flat) ahead: vec2f,
}

@vertex
fn vertex_drop(
    @builtin(vertex_index) index: u32,
    @location(0) at: vec2f,
    @location(1) along: vec2f,
    @location(2) radius: f32,
) -> Drop {
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    let corner = corners[index];
    let reach = length(along);
    let ahead = select(vec2f(0.0, 1.0), along / max(reach, 1e-9), reach > 1e-9);
    let side = vec2f(ahead.y, -ahead.x);
    let uv = at + side * corner.x * radius + ahead * corner.y * max(reach, radius);
    var out: Drop;
    out.clip = vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.place = corner;
    out.ahead = ahead;
    return out;
}

@fragment
fn fragment_drop(in: Drop) -> @location(0) vec4f {
    // The front is round and the tail thinner.
    let thin = 1.0 - 0.35 * saturate(-in.place.y);
    let place = vec2f(in.place.x / thin, in.place.y);
    let out = length(place);
    let covered = saturate((1.0 - out) / max(fwidth(out), 0.12));
    // Water stands like a flat dome: level in the middle and steep at the rim.
    let side = vec2f(in.ahead.y, -in.ahead.x);
    let tilt = side * place.x + in.ahead * place.y;
    return vec4f(clamp(tilt, vec2f(-1.0), vec2f(1.0)) * 0.5 + 0.5, 1.0, covered);
}

@group(0) @binding(0) var behind: texture_2d<f32>;

// One triangle that covers the screen.
@vertex
fn vertex_screen(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fragment_copy(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return textureLoad(behind, vec2i(at.xy), 0);
}
