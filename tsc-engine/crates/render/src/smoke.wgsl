// Smoke and steam: squares that face the camera, over the finished picture (spec: particles.md).

@group(1) @binding(1) var picture_map: texture_2d<f32>;
// The renderer changes the type when the scene has several samples.
@group(2) @binding(0) var depth_map: texture_depth_2d;

// What the light is multiplied by without deferred mode.
override BRIGHTNESS: f32 = 1.0;

// Metres to the near plane, as in `camera.rs`.
const NEAR = 0.1;

struct Corner {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) colour: vec4f,
    // From the middle of the square, to the right and up as the camera sees it.
    @location(2) offset: vec2f,
    // How far it has faded into the fog.
    @location(3) fog: f32,
    // Where it is in the picture, from its left and top, 0 to 1, and metres ahead of the camera. The
    // whole of a square is as far ahead, so these are even across it.
    @location(4) screen: vec3f,
}

@vertex
fn vertex(
    @builtin(vertex_index) index: u32,
    // The middle, relative to the camera, and half a side.
    @location(0) place: vec4f,
    @location(1) turn: f32,
    @location(2) colour: vec4f,
    @location(3) uv: vec4f,
) -> Corner {
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    let corner = corners[index];
    let across = vec2f(cos(turn), sin(turn));
    let offset = place.w * (corner.x * across + corner.y * vec2f(-across.y, across.x));
    let position = place.xyz + frame.camera_right * offset.x + frame.camera_up * offset.y;
    var out: Corner;
    out.clip = frame.view_projection * vec4f(position, 1.0);
    out.uv = mix(uv.xw, uv.zy, corner * 0.5 + 0.5);
    out.colour = colour;
    out.offset = offset;
    out.fog = 1.0 - exp(-frame.fog_density * length(position));
    let middle = out.clip.xy / max(out.clip.w, NEAR);
    out.screen = vec3f(middle * vec2f(0.5, -0.5) + 0.5, out.clip.w);
    return out;
}

// Metres that the scene lies behind the square.
fn room_behind(screen: vec3f) -> f32 {
    let size = vec2f(textureDimensions(depth_map));
    let pixel = clamp(screen.xy * size, vec2f(0.0), size - 1.0);
    // Depths are reversed, and 0 where there is nothing.
    return NEAR / max(textureLoad(depth_map, vec2i(pixel), 0), 1e-7) - screen.z;
}

// What is left of a square where it goes into something: all of it a metre in front.
fn softness(screen: vec3f) -> f32 {
    return smoothstep(0.0, 1.0, room_behind(screen));
}

fn texel(in: Corner) -> vec4f {
    return textureSample(picture_map, texture_sampler, in.uv) * in.colour;
}

@fragment
fn fragment_even(in: Corner) -> @location(0) vec4f {
    let own = texel(in);
    let lit = own.rgb * global_light();
    return vec4f(mix(lit, frame.fog_colour, in.fog), own.a * softness(in.screen));
}

@fragment
fn fragment_ball(in: Corner) -> @location(0) vec4f {
    let own = texel(in);
    // The original takes the offset for one along the axes of the world, and the camera's axes for
    // rows, not columns. So the light does not turn with the camera as that of a real ball would.
    let aside = vec3f(in.offset, 0.0);
    let ahead = cross(frame.camera_right, frame.camera_up);
    let turned = vec3f(
        dot(aside, frame.camera_right),
        dot(aside, frame.camera_up),
        dot(aside, ahead),
    );
    let normal = turned / max(length(turned), 1e-6);
    let wrapped = dot(normal, frame.sun_direction) * 0.5 + 0.5;
    let light = frame.ambient + frame.sun_colour * saturate(wrapped * wrapped);
    return vec4f(mix(own.rgb * light, frame.fog_colour, in.fog), own.a * softness(in.screen));
}

@fragment
fn fragment_glowing(in: Corner) -> @location(0) vec4f {
    let own = textureSample(picture_map, texture_sampler, in.uv);
    let alpha = own.a * saturate((1.0 - in.fog) * in.colour.a) * softness(in.screen);
    if alpha <= 1.0 / 255.0 {
        discard;
    }
    return vec4f(own.rgb * in.colour.rgb, alpha);
}

// Without deferred mode: in an even grey light, with the fog of its models and hard edges.
@fragment
fn fragment_plain(in: Corner) -> @location(0) vec4f {
    let own = texel(in);
    if own.a <= 1.0 / 255.0 || room_behind(in.screen) < 0.0 {
        discard;
    }
    let light = dot(global_light(), vec3f(1.0 / 3.0)) * BRIGHTNESS;
    let range = frame.fog_range;
    let fog = saturate((in.screen.z - range.x) / max(range.y - range.x, 1e-3));
    return vec4f(mix(saturate(own.rgb * light), frame.fog_colour, fog), own.a);
}
