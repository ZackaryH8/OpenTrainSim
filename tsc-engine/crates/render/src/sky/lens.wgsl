// The ghosts that the sun makes in the lens, over the finished scene. Follows `frame.wgsl`,
// `terms.wgsl` and what `open.wgsl` binds.

struct Ghost {
    @builtin(position) clip: vec4f,
    @location(0) colour: vec3f,
    @location(1) uv: vec2f,
}

@group(1) @binding(1) var hexagon: texture_2d<f32>;
// The renderer changes the type when the scene has several samples.
@group(2) @binding(0) var depth_map: texture_depth_2d;
// The clouds before they went over the sky.
@group(2) @binding(1) var cloud_map: texture_2d<f32>;

// Size, and place on the line from the sun through the middle of the screen.
const GHOSTS = array<vec2f, 16>(
    vec2f(0.5, 1.0),
    vec2f(0.1, 0.75), vec2f(0.1, 0.7), vec2f(0.2, 0.5),
    vec2f(0.25, 0.4), vec2f(0.3, 0.2), vec2f(0.3, 0.1),
    vec2f(0.2, 0.0), vec2f(0.25, 0.1), vec2f(0.3, -0.25),
    vec2f(0.2, -0.4), vec2f(1.0, -2.0),
    vec2f(0.25, -0.6), vec2f(0.3, -1.0), vec2f(0.4, -1.3), vec2f(0.7, -1.6),
);

fn ghost_colour(number: u32) -> vec3f {
    if number == 0u {
        return vec3f(1.0, 0.0, 0.0);
    } else if number < 7u {
        return vec3f(0.0, 0.216, 0.436);
    } else if number < 12u {
        return vec3f(0.682, 0.341, 0.0);
    }
    return vec3f(0.533, 0.647, 0.086);
}

// How much of the sun's disc nothing stands in front of.
fn sun_shown() -> f32 {
    let size = vec2f(textureDimensions(depth_map));
    var shown = 0.0;
    for (var i = 0; i < 16; i++) {
        let at = (vec2f(f32(i % 4), f32(i / 4)) + 0.5) * 0.5 - 1.0;
        let across = (frame.camera_right * at.x + frame.camera_up * at.y) * 0.015734;
        let clip = frame.view_projection * vec4f(open.to_sun_low.xyz + across, 1.0);
        let ndc = clip.xy / max(clip.w, 1e-6);
        if any(abs(ndc) > vec2f(1.0)) {
            continue;
        }
        let pixel = min((ndc * vec2f(0.5, -0.5) + 0.5) * size, size - 1.0);
        if textureLoad(depth_map, vec2i(pixel), 0) <= 0.0 {
            shown += 1.0 / 16.0;
        }
    }
    return shown;
}

// How far the picture at the sun's place is from white, which weakens the ghosts.
fn dimness() -> f32 {
    let disc = open.sun_disc_glow.rgb;
    let glow = disc * open.sun_disc_glow.w;
    let sky = saturate(sky_colour(open.to_sun_low.xyz) + disc * disc + glow * glow);
    let place = open.flare.xy * vec2f(0.5, -0.5) + 0.5;
    let clouds = textureSampleLevel(cloud_map, texture_sampler, place, 0.0);
    let missing = 1.0 - (clouds.rgb + sky * (1.0 - clouds.a));
    return 4.0 * dot(missing, missing);
}

@vertex
fn vertex_ghost(@builtin(vertex_index) index: u32, @builtin(instance_index) number: u32) -> Ghost {
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    var ghosts = GHOSTS;
    let corner = corners[index];
    let ghost = ghosts[number];
    let strength = max(sun_shown() - dimness(), 0.0);
    let half = ghost.x * 0.2 * vec2f(1.0 / open.flare.w, 1.0) * select(0.0, 1.0, strength > 0.0);
    return Ghost(
        vec4f(open.flare.xy * ghost.y + corner * half, 0.0, 1.0),
        ghost_colour(number) * (0.7 * strength),
        vec2f(corner.x, -corner.y) * 0.5 + 0.5,
    );
}

@fragment
fn fragment_ghost(input: Ghost) -> @location(0) vec4f {
    return vec4f(textureSample(hexagon, texture_sampler, input.uv).rgb * input.colour, 1.0);
}
