// The glare of lamps and the ghosts of a lens flare: textured quads that are added to the picture.

struct Quad {
    // A glare: relative to the camera. A ghost: its centre in clip space.
    @location(0) centre: vec3f,
    // Half the width and height, in metres for a glare and in clip space for a ghost.
    @location(1) half: vec2f,
    // Which of the texture's pictures, side by side, and how many it has.
    @location(2) picture: vec2f,
    @location(3) colour: vec4f,
}

struct QuadOut {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) colour: vec4f,
}

@group(1) @binding(1) var picture_map: texture_2d<f32>;

fn corner(index: u32) -> vec2f {
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    return corners[index];
}

fn shape(quad: Quad, corner: vec2f) -> QuadOut {
    var out: QuadOut;
    out.uv = vec2f(
        (quad.picture.x + corner.x * 0.5 + 0.5) / quad.picture.y,
        0.5 - corner.y * 0.5,
    );
    out.colour = quad.colour;
    return out;
}

@vertex
fn vertex_glare(@builtin(vertex_index) index: u32, quad: Quad) -> QuadOut {
    let corner = corner(index);
    var out = shape(quad, corner);
    let position = quad.centre + frame.camera_right * corner.x * quad.half.x
        + frame.camera_up * corner.y * quad.half.y;
    out.clip = frame.view_projection * vec4f(position, 1.0);
    return out;
}

@vertex
fn vertex_ghost(@builtin(vertex_index) index: u32, quad: Quad) -> QuadOut {
    let corner = corner(index);
    var out = shape(quad, corner);
    out.clip = vec4f(quad.centre.xy + corner * quad.half, 0.5, 1.0);
    return out;
}

@fragment
fn fragment_quad(in: QuadOut) -> @location(0) vec4f {
    let texel = textureSample(picture_map, texture_sampler, in.uv);
    return vec4f(texel.rgb * texel.a * in.colour.rgb * in.colour.a, 1.0);
}
