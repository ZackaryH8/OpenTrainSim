// Flat stretches of water. Follows `frame.wgsl`.
//
// What lies below shows through by blending: the colours are already multiplied by how much they
// cover, and the alpha is how much they do.

struct Waves {
    // Where the camera is, X and Z in metres, less whole numbers of every wave picture's size.
    eye: vec2f,
    // How far the two layers of waves have moved, in pictures.
    moved: vec2f,
}

@group(1) @binding(0) var<uniform> waves: Waves;
@group(1) @binding(1) var wave_map: texture_2d<f32>;
// The sky as the camera's image in a level mirror sees it, the right way up.
@group(1) @binding(2) var mirror_map: texture_2d<f32>;
// The renderer changes the type when the scene has several samples.
@group(1) @binding(3) var depth_map: texture_depth_2d;
// As `mirror_map`, with the ground above the water in front of the sky.
@group(1) @binding(4) var ground_mirror_map: texture_2d<f32>;

// How near the camera sees, in metres, and the samples of each pixel of the scene.
override NEAR: f32 = 0.1;
override SAMPLES: i32 = 1;

struct Surface {
    // The middle, relative to the camera, and half its sides.
    @location(0) centre: vec3f,
    @location(1) side_x: vec3f,
    @location(2) side_z: vec3f,
    @location(3) colour: vec3f,
    // Metres.
    @location(4) murk_depth: f32,
    // 1 if `ground_mirror_map` is for its height.
    @location(5) has_ground: f32,
}

struct Point {
    @builtin(position) clip: vec4f,
    // Relative to the camera.
    @location(0) position: vec3f,
    @location(1) @interpolate(flat) colour: vec3f,
    @location(2) @interpolate(flat) murk_depth: f32,
    @location(3) @interpolate(flat) has_ground: f32,
}

@vertex
fn vertex_water(@builtin(vertex_index) index: u32, surface: Surface) -> Point {
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    let corner = corners[index];
    let position = surface.centre + surface.side_x * corner.x + surface.side_z * corner.y;
    let clip = frame.view_projection * vec4f(position, 1.0);
    return Point(clip, position, surface.colour, surface.murk_depth, surface.has_ground);
}

// The way the surface faces, from two layers of waves, the second `size` metres wide.
fn wave_normal(position: vec3f, size: f32) -> vec3f {
    let place = position.xz + waves.eye;
    let first = place / 9.0 + vec2f(waves.moved.x, 0.0);
    let second = place / size + vec2f(0.0, waves.moved.y);
    let sum = textureSample(wave_map, texture_sampler, first).xyz
        + textureSample(wave_map, texture_sampler, second).xyz;
    return normalize(sum - 1.0);
}

fn highlight(view: vec3f, normal: vec3f, exponent: f32) -> f32 {
    return pow(max(dot(reflect(view, normal), frame.sun_direction), 0.0), exponent);
}

// The depth of the farthest thing drawn at a pixel. Depths are reversed: farther is less. Of
// several samples some may be of what stands in front of the water.
fn depth_behind(pixel: vec2i) -> f32 {
    var depth = 1.0;
    for (var i = 0; i < SAMPLES; i++) {
        depth = min(depth, textureLoad(depth_map, pixel, i));
    }
    return depth;
}

// What is in the mirror at a place of its picture. The outermost half texels would show the other edge.
fn mirror(place: vec2f, has_ground: bool) -> vec3f {
    if has_ground {
        let edge = 0.5 / vec2f(textureDimensions(ground_mirror_map));
        return textureSampleLevel(ground_mirror_map, texture_sampler, clamp(place, edge, 1.0 - edge), 0.0).rgb;
    }
    let edge = 0.5 / vec2f(textureDimensions(mirror_map));
    return textureSampleLevel(mirror_map, texture_sampler, clamp(place, edge, 1.0 - edge), 0.0).rgb;
}

// Water that mirrors the ground and the sky.
@fragment
fn fragment_mirror(input: Point) -> @location(0) vec4f {
    let waved = wave_normal(input.position, 7.0);
    let view = normalize(input.position);
    let size = vec2f(textureDimensions(depth_map));

    // How far behind the surface what is under it is. Both are distances ahead of the camera.
    let ahead = 1.0 / input.clip.w;
    let bed = NEAR / max(depth_behind(vec2i(input.clip.xy)), 1e-9);
    let depth = max(bed - ahead - 0.2, 0.0);

    // Shallow water is calmer. As in the original, this is not made one long again.
    let normal = mix(vec3f(0.0, 1.0, 0.0), waved, saturate(0.1 + 0.1 * depth));
    // Beyond 1000 m the waves move the picture the other way, as in the original.
    let wobble = normal.xz * 0.05 * (1.0 - ahead / 1000.0);
    // Further away the picture is read a little lower on the screen.
    let seen = input.clip.xy / size - wobble + vec2f(0.0, 0.00002 * ahead);
    // The mirror's picture is upside down to the screen.
    let mirrored = mirror(vec2f(seen.x, 1.0 - seen.y), input.has_ground > 0.5);

    let across = 1.0 - abs(dot(view, normal));
    let share = 0.3 + 0.7 * across * across;
    var murk = select(1.0, saturate(depth / max(input.murk_depth, 1e-6)), input.murk_depth > 0.0);
    if murk >= 0.95 {
        murk = 1.0;
    }
    let below = (1.0 - share) * murk * input.colour * global_light();
    let shine = frame.sun_colour * (2.0 * share * highlight(view, normal, 128.0));
    let colour = 0.75 * (below + share * mirrored) + shine;

    let shore = min(3.0 * depth, 1.0);
    let through = 1.0 - shore + shore * 0.75 * (1.0 - share) * (1.0 - murk);
    return vec4f(colour * shore, 1.0 - through);
}

// Water that only mirrors a fixed picture, whatever is around it.
@fragment
fn fragment_plain(input: Point) -> @location(0) vec4f {
    let normal = wave_normal(input.position, 13.0);
    let view = normalize(input.position);
    let share = 0.3 + 0.4 * pow(1.0 - abs(dot(view, normal)), 5.0);
    let mirrored = textureSample(surroundings_map, texture_sampler, reflect(view, normal)).rgb;
    let light = global_light() * 0.9;
    let shine = frame.sun_colour * (2.0 * share * highlight(view, normal, 64.0));
    // ASSUMPTION(Q147): what shows through is darkened alike in all colours.
    let through = (1.0 - share) * dot(light, vec3f(1.0 / 3.0));
    return vec4f(light * share * mirrored + shine, 1.0 - through);
}

// Only leaves its depth.
@fragment
fn fragment_nothing() -> @location(0) vec4f {
    return vec4f(0.0);
}
