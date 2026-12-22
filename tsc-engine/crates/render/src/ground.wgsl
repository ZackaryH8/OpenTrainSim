// The ground. Spec: tsc-spec/specs/terrain.md

struct Layer {
    // Number in the palette, counted from 1.
    texture: u32,
    // At the corners, four signed bytes: south-west, south-east, north-west, north-east.
    strengths: u32,
}

// Red, green and blue, with the detail (0 to 31) times 8 in alpha.
@group(1) @binding(0) var pictures: texture_2d_array<f32>;
@group(1) @binding(1) var picture_sampler: sampler;
// For each texture twice its first picture, plus 1 if it has eight that fit together.
@group(1) @binding(2) var<storage, read> palette: array<u32>;
// Which of the eight to show, for 32 by 32 cells.
@group(1) @binding(3) var<storage, read> choices: array<u32>;

// For each cell its first layer, times 256, plus the number of layers.
@group(2) @binding(0) var<storage, read> cells: array<u32>;
@group(2) @binding(1) var<storage, read> layers: array<Layer>;

const CELLS = 128u;
const SPACING = 8.0;

struct GroundIn {
    @location(0) height: f32,
    // In samples from the south-west corner.
    @location(1) at: vec2u,
    // East and north parts.
    @location(2) normal: vec2f,
    // The tile's south-west corner at sea level, relative to the camera.
    @location(3) origin: vec3f,
}

struct GroundOut {
    @builtin(position) clip: vec4f,
    @location(0) at: vec2f,
    @location(1) normal: vec3f,
    // Relative to the camera.
    @location(2) position: vec3f,
}

@vertex
fn vertex_ground(in: GroundIn) -> GroundOut {
    var out: GroundOut;
    let at = vec2f(in.at);
    let position = in.origin + vec3f(at.x * SPACING, in.height, at.y * SPACING);
    out.clip = frame.view_projection * vec4f(position, 1.0);
    out.at = at;
    out.position = position;
    let up = sqrt(max(1.0 - dot(in.normal, in.normal), 0.0));
    out.normal = vec3f(in.normal.x, up, in.normal.y);
    return out;
}

@fragment
fn fragment_ground(in: GroundOut) -> @location(0) vec4f {
    let across = dpdx(in.at);
    let down = dpdy(in.at);
    let cell = min(vec2u(max(in.at, vec2f(0.0))), vec2u(CELLS - 1u));
    let inside = saturate(in.at - vec2f(cell));
    let choice = choices[(cell.y & 31u) * 32u + (cell.x & 31u)];

    var colour = vec3f(0.5);
    var strongest = -1000.0;
    let packed = cells[cell.y * CELLS + cell.x];
    let first = packed >> 8u;
    for (var index = first; index < first + (packed & 255u); index++) {
        let layer = layers[index];
        if layer.texture > arrayLength(&palette) {
            continue;
        }
        let entry = palette[layer.texture - 1u];
        let picture = (entry >> 1u) + (entry & 1u) * choice;
        let texel = textureSampleGrad(pictures, picture_sampler, inside, picture, across, down);
        let corners = unpack4x8snorm(layer.strengths) * 127.0;
        let south = mix(corners.x, corners.y, inside.x);
        let north = mix(corners.z, corners.w, inside.x);
        let strength = mix(south, north, inside.y) + texel.a * 255.0 / 8.0;
        colour = mix(colour, texel.rgb, saturate((strength - strongest) / 16.0));
        strongest = max(strongest, strength);
    }
    let lit = diffuse(colour, normalize(in.normal), 1.0);
    return vec4f(fogged(lit, in.position), 1.0);
}
