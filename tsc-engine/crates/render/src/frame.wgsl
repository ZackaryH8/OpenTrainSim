// Shared by all shaders.

struct Frame {
    // From positions relative to the camera to clip space.
    view_projection: mat4x4f,
    // Towards the sun or the moon, whichever gives the light.
    sun_direction: vec3f,
    sun_colour: vec3f,
    ambient: vec3f,
    // Seconds.
    time: f32,
    camera_right: vec3f,
    camera_up: vec3f,
    fog_colour: vec3f,
    // Per metre.
    fog_density: f32,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var texture_sampler: sampler;
@group(0) @binding(2) var surroundings_map: texture_cube<f32>;

// Set for surfaces that are added to the picture.
override FOG_TO_BLACK: bool = false;

fn sunlight(normal: vec3f) -> f32 {
    return saturate(dot(normal, frame.sun_direction));
}

// `openness` is how much of the ambient light gets there.
fn diffuse(albedo: vec3f, normal: vec3f, openness: f32) -> vec3f {
    return albedo * (openness * frame.ambient + sunlight(normal) * frame.sun_colour);
}

// `position` is relative to the camera.
fn fogged(colour: vec3f, position: vec3f) -> vec3f {
    let fog = 1.0 - exp(-frame.fog_density * length(position));
    return mix(colour, select(frame.fog_colour, vec3f(0.0), FOG_TO_BLACK), fog);
}
