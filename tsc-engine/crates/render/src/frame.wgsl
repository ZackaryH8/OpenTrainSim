// Shared by all shaders.

struct Frame {
    // From positions relative to the camera to clip space.
    view_projection: mat4x4f,
    // Towards the sun.
    sun_direction: vec3f,
    sun_colour: vec3f,
    ambient: vec3f,
    // Seconds.
    time: f32,
    camera_right: vec3f,
    camera_up: vec3f,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var texture_sampler: sampler;

fn sunlight(normal: vec3f) -> f32 {
    return saturate(dot(normal, frame.sun_direction));
}

// `openness` is how much of the ambient light gets there.
fn diffuse(albedo: vec3f, normal: vec3f, openness: f32) -> vec3f {
    return albedo * (openness * frame.ambient + sunlight(normal) * frame.sun_colour);
}
