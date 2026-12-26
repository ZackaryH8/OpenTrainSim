// The glare of lamps and the ghosts of a lens flare: textured quads that are added to the picture.
// The pictures' alpha is not used.

struct Quad {
    // A glare: relative to the camera. A ghost: its centre in clip space.
    @location(0) centre: vec3f,
    // Half the width and height, in metres for a glare and in clip space for a ghost.
    @location(1) half: vec2f,
    // Which of the texture's pictures, side by side, and how many it has.
    @location(2) picture: vec2f,
    @location(3) colour: vec4f,
    // For a ghost, the small quad at its lamp that has to be seen: centre relative to the
    // camera and half its width and height in metres.
    @location(4) probe: vec3f,
    @location(5) probe_half: vec2f,
}

struct QuadOut {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) colour: vec4f,
}

@group(1) @binding(1) var picture_map: texture_2d<f32>;
// Only the ghosts read it. The renderer changes the type when the scene has several samples.
@group(2) @binding(0) var depth_map: texture_depth_2d;

fn corner(index: u32) -> vec2f {
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    return corners[index];
}

fn facing_camera(centre: vec3f, offset: vec2f) -> vec4f {
    let position = centre + frame.camera_right * offset.x + frame.camera_up * offset.y;
    return frame.view_projection * vec4f(position, 1.0);
}

// Whether any of a grid of points of the quad is on the screen with nothing nearer in front.
fn seen(centre: vec3f, half: vec2f) -> bool {
    let size = vec2f(textureDimensions(depth_map));
    for (var i = 0; i < 16; i++) {
        let at = (vec2f(f32(i % 4), f32(i / 4)) + 0.5) * 0.5 - 1.0;
        let clip = facing_camera(centre, at * half);
        if clip.w <= 0.0 {
            continue;
        }
        let ndc = clip.xyz / clip.w;
        if any(abs(ndc.xy) > vec2f(1.0)) {
            continue;
        }
        let pixel = min((ndc.xy * vec2f(0.5, -0.5) + 0.5) * size, size - 1.0);
        // Depths are reversed: nearer is greater.
        if ndc.z >= textureLoad(depth_map, vec2i(pixel), 0) {
            return true;
        }
    }
    return false;
}

@vertex
fn vertex_glare(@builtin(vertex_index) index: u32, quad: Quad) -> QuadOut {
    let corner = corner(index);
    var out: QuadOut;
    // The original lays the picture on its side: across the picture goes up the screen.
    out.uv = corner.yx * 0.5 + 0.5;
    out.colour = quad.colour;
    out.clip = facing_camera(quad.centre, corner * quad.half);
    return out;
}

@vertex
fn vertex_ghost(@builtin(vertex_index) index: u32, quad: Quad) -> QuadOut {
    let corner = corner(index);
    var out: QuadOut;
    out.uv = vec2f(
        (quad.picture.x + corner.x * 0.5 + 0.5) / quad.picture.y,
        0.5 - corner.y * 0.5,
    );
    out.colour = quad.colour;
    out.clip = vec4f(quad.centre.xy + corner * quad.half, 0.5, 1.0);
    if !seen(quad.probe, quad.probe_half) {
        // All corners in one place draws nothing.
        out.clip = vec4f(0.0, 0.0, 0.0, 1.0);
    }
    return out;
}

@fragment
fn fragment_glare(in: QuadOut) -> @location(0) vec4f {
    // The original sharpens the glare by two levels of the texture.
    let texel = textureSampleBias(picture_map, texture_sampler, in.uv, -2.0);
    return vec4f(texel.rgb * in.colour.rgb * in.colour.a, 1.0);
}

@fragment
fn fragment_ghost(in: QuadOut) -> @location(0) vec4f {
    let texel = textureSample(picture_map, texture_sampler, in.uv);
    return vec4f(texel.rgb * in.colour.rgb * in.colour.a, 1.0);
}
