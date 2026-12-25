// What is done to the finished picture: making it smaller, and softening its edges.

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var nearest: sampler;
@group(0) @binding(2) var smooth_sampler: sampler;

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
}

// One triangle that covers the screen.
@vertex
fn vertex_screen(@builtin(vertex_index) index: u32) -> Out {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Out;
    out.clip = vec4f(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
    out.uv = corner;
    return out;
}

// Where the game looks for the pixels of a supersampled picture, in pixels of the screen. All count
// the same. Rounded from what its shader works out (antialiasing.md, "Supersampling").
const SPOTS = array<vec2f, 4>(
    vec2f(0.63004, 0.44469),
    vec2f(0.32102, 0.45982),
    vec2f(0.12361, -0.00605),
    vec2f(0.38042, 0.3618),
);

@fragment
fn fragment_shrink(in: Out) -> @location(0) vec4f {
    // Screen pixels as a part of the picture.
    let pixel = vec2f(dpdx(in.uv.x), dpdy(in.uv.y));
    var sum = vec3f(0.0);
    for (var i = 0; i < 4; i++) {
        let offset = SPOTS[i] * pixel;
        sum += textureSampleLevel(picture, nearest, in.uv + offset, 0.0).rgb;
        sum += textureSampleLevel(picture, nearest, in.uv - offset, 0.0).rgb;
    }
    return vec4f(sum / 8.0, 1.0);
}

// FXAA, by the published method, with the game's strength (antialiasing.md, "FXAA").
const SOFTNESS = 0.75;
const LEAST_CONTRAST = 0.125;
const LEAST_CONTRAST_IN_DARK = 0.0312;
// How far each step along an edge goes, in pixels.
const STEPS = array<f32, 12>(1.0, 1.0, 1.0, 1.0, 1.0, 1.5, 2.0, 2.0, 2.0, 2.0, 4.0, 8.0);

fn brightness(uv: vec2f) -> f32 {
    let colour = textureSampleLevel(picture, smooth_sampler, uv, 0.0).rgb;
    return dot(colour, vec3f(0.299, 0.587, 0.114));
}

@fragment
fn fragment_fxaa(in: Out) -> @location(0) vec4f {
    let pixel = 1.0 / vec2f(textureDimensions(picture));
    let here = in.uv;
    let colour = textureSampleLevel(picture, smooth_sampler, here, 0.0);
    let middle = brightness(here);
    let up = brightness(here + vec2f(0.0, -1.0) * pixel);
    let down = brightness(here + vec2f(0.0, 1.0) * pixel);
    let left = brightness(here + vec2f(-1.0, 0.0) * pixel);
    let right = brightness(here + vec2f(1.0, 0.0) * pixel);
    let brightest = max(middle, max(max(up, down), max(left, right)));
    let darkest = min(middle, min(min(up, down), min(left, right)));
    let contrast = brightest - darkest;
    if contrast < max(LEAST_CONTRAST_IN_DARK, brightest * LEAST_CONTRAST) {
        return vec4f(colour.rgb, 1.0);
    }
    let up_left = brightness(here + vec2f(-1.0, -1.0) * pixel);
    let up_right = brightness(here + vec2f(1.0, -1.0) * pixel);
    let down_left = brightness(here + vec2f(-1.0, 1.0) * pixel);
    let down_right = brightness(here + vec2f(1.0, 1.0) * pixel);

    // A lone pixel or thin line is blended by how much it differs from all around it.
    let around = (2.0 * (up + down + left + right) + up_left + up_right + down_left + down_right)
        / 12.0;
    let lone = smoothstep(0.0, 1.0, abs(around - middle) / contrast);
    let blend_lone = lone * lone * SOFTNESS;

    // Which way the edge runs: brightness changes most across it.
    let across_rows = abs(up_left + down_left - 2.0 * left)
        + 2.0 * abs(up + down - 2.0 * middle)
        + abs(up_right + down_right - 2.0 * right);
    let across_columns = abs(up_left + up_right - 2.0 * up)
        + 2.0 * abs(left + right - 2.0 * middle)
        + abs(down_left + down_right - 2.0 * down);
    let level = across_rows >= across_columns;
    let along = select(vec2f(0.0, pixel.y), vec2f(pixel.x, 0.0), level);
    let before = select(left, up, level);
    let after = select(right, down, level);
    // The edge is on the side with the bigger change.
    let is_before = abs(before - middle) >= abs(after - middle);
    let across = select(vec2f(pixel.x, 0.0), vec2f(0.0, pixel.y), level)
        * select(1.0, -1.0, is_before);
    let other = select(after, before, is_before);
    let edge = (middle + other) / 2.0;
    let change = abs(other - middle) / 4.0;

    // Walk both ways along the edge to where it ends.
    let start = here + across / 2.0;
    var distances = vec2f(0.0);
    var ends = vec2f(0.0);
    var found = vec2<bool>(false, false);
    for (var i = 0; i < 12; i++) {
        distances += select(vec2f(STEPS[i]), vec2f(0.0), found);
        // The last step is a guess at where the end is.
        if all(found) || i == 11 {
            break;
        }
        if !found.x {
            ends.x = brightness(start - along * distances.x) - edge;
        }
        if !found.y {
            ends.y = brightness(start + along * distances.y) - edge;
        }
        found = abs(ends) >= vec2f(change);
    }
    let nearer_first = distances.x < distances.y;
    let end = select(ends.y, ends.x, nearer_first);
    let nearer = min(distances.x, distances.y);
    // Only pixels on the side that the edge steps towards move.
    let steps_here = (end < 0.0) != (middle < edge);
    let blend_edge = select(0.0, 0.5 - nearer / (distances.x + distances.y), steps_here);
    let moved = here + across * max(blend_edge, blend_lone);
    return vec4f(textureSampleLevel(picture, smooth_sampler, moved, 0.0).rgb, 1.0);
}
