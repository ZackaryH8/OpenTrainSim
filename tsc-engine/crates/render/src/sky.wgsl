// The sky dome, the sun and moon, and the cloud layers, all behind everything. Follows
// `frame.wgsl`.

struct Part {
    // From the mesh to positions relative to the camera, and for its normals.
    matrix: mat4x4f,
    normals: mat4x4f,
    // A cloud layer's solidity; a sprite's direction and distance.
    extra: vec4f,
    // A sprite's half size and half a texel across and down.
    sprite: vec4f,
}

struct Sky {
    parts: array<Part, 6>,
    upper: vec4f,
    lower: vec4f,
    glare: vec4f,
    cloud: vec4f,
    sun: vec3f,
    glare_amount: f32,
    gradient_height: f32,
    fog_amount: f32,
}

@group(1) @binding(0) var<uniform> sky: Sky;
@group(1) @binding(1) var picture: texture_2d<f32>;

struct Corner {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
}

struct Point {
    @builtin(position) clip: vec4f,
    // Relative to the camera.
    @location(0) position: vec3f,
    @location(1) colour: vec4f,
    @location(2) uv: vec2f,
}

// At the farthest depth, which is 0.
fn point(position: vec3f, colour: vec4f, uv: vec2f) -> Point {
    var clip = frame.view_projection * vec4f(position, 1.0);
    clip.z = 0.0;
    return Point(clip, position, colour, uv);
}

// The original fogs the sky as if it were this far ahead, from its near to its far plane as
// the fog's end comes within a kilometre.
fn sky_fogged(colour: vec3f, position: vec3f) -> vec3f {
    let ahead = mix(0.05, 50000.0, sky.fog_amount);
    let forward = cross(frame.camera_right, frame.camera_up);
    let cosine = max(dot(normalize(position), forward), 1e-3);
    let fog = 1.0 - exp(-frame.fog_density * ahead / cosine);
    return mix(colour, frame.fog_colour, fog);
}

@vertex
fn vertex_dome(corner: Corner) -> Point {
    let position = (sky.parts[0].matrix * vec4f(corner.position, 1.0)).xyz;
    let height = max(sky.gradient_height, 1e-4);
    let up = saturate((corner.position.y + 20.0) / height);
    return point(position, mix(sky.lower, sky.upper, up), corner.uv);
}

@fragment
fn fragment_dome(input: Point) -> @location(0) vec4f {
    let towards = saturate(dot(sky.sun, normalize(input.position)));
    // Direct3D's pow(0, 0) is 1.
    var glare = 1.0;
    if sky.glare_amount > 0.0 {
        glare = pow(towards, sky.glare_amount);
    }
    let colour = input.colour.rgb + glare * sky.glare.rgb;
    return vec4f(sky_fogged(saturate(colour), input.position), 1.0);
}

// Lit at its corners by the one light and the ambient, as the fixed-function pipeline does.
@vertex
fn vertex_cloud(corner: Corner, @builtin(instance_index) number: u32) -> Point {
    let part = sky.parts[number];
    let position = (part.matrix * vec4f(corner.position, 1.0)).xyz;
    let normal = normalize((part.normals * vec4f(corner.normal, 0.0)).xyz);
    let lit = saturate(frame.ambient + sunlight(normal) * frame.sun_colour);
    return point(position, vec4f(lit * sky.cloud.rgb, part.extra.x), corner.uv);
}

@fragment
fn fragment_cloud(input: Point) -> @location(0) vec4f {
    let colour = textureSample(picture, texture_sampler, input.uv) * input.colour;
    return vec4f(sky_fogged(colour.rgb, input.position), colour.a);
}

// A square facing the camera, `number` saying whether it is the sun or the moon.
@vertex
fn vertex_sprite(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) number: u32,
) -> Point {
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    let corner = corners[index];
    let part = sky.parts[number];
    let centre = part.extra.xyz * part.extra.w;
    let across = frame.camera_right * corner.x + frame.camera_up * corner.y;
    let inset = part.sprite.yz;
    let uv = mix(inset, 1.0 - inset, vec2f(corner.x, -corner.y) * 0.5 + 0.5);
    return point(centre + across * part.sprite.x, vec4f(1.0), uv);
}

@fragment
fn fragment_sprite(input: Point) -> @location(0) vec4f {
    let colour = textureSample(picture, texture_sampler, input.uv);
    return vec4f(sky_fogged(colour.rgb, input.position), colour.a);
}
