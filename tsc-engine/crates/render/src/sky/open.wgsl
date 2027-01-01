// The open sky behind everything: its light, the stars, the sun and the moon, and the clouds as they
// were drawn into a picture of their own. Follows `frame.wgsl` and `terms.wgsl`.

@group(1) @binding(1) var picture: texture_2d<f32>;

struct Point {
    @builtin(position) clip: vec4f,
    // Relative to the camera.
    @location(0) position: vec3f,
    @location(1) colour: vec3f,
    @location(2) uv: vec2f,
}

// At the farthest depth, which is 0.
fn point(position: vec3f, colour: vec3f, uv: vec2f) -> Point {
    var clip = frame.view_projection * vec4f(position, 1.0);
    clip.z = 0.0;
    return Point(clip, position, colour, uv);
}

fn corner(index: u32) -> vec2f {
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    return corners[index];
}

// How much of the sky fog leaves: see `sky_fogged` in `sky.wgsl`.
fn clear_of_fog(position: vec3f) -> f32 {
    let ahead = mix(0.05, 50000.0, open.moon_disc_fog.w);
    let forward = cross(frame.camera_right, frame.camera_up);
    let cosine = max(dot(normalize(position), forward), 1e-3);
    return exp(-frame.fog_density * ahead / cosine);
}

// A box round the camera.
@vertex
fn vertex_sky(@builtin(vertex_index) index: u32) -> Point {
    let at = corner(index % 6u);
    let side = index / 6u;
    let way = select(-1.0, 1.0, side % 2u == 1u);
    var position = vec3f(at, way);
    switch side / 2u {
        case 0u: { position = position.zxy; }
        case 1u: { position = position.xzy; }
        default: {}
    }
    return point(position * 100.0, vec3f(0.0), vec2f(0.0));
}

@fragment
fn fragment_sky(input: Point) -> @location(0) vec4f {
    let colour = sky_colour(normalize(input.position));
    return vec4f(mix(frame.fog_colour, colour, clear_of_fog(input.position)), 1.0);
}

// A square `size` half wide, one ahead.
fn disc(towards: vec3f, right: vec3f, size: f32, colour: vec3f, index: u32) -> Point {
    let at = corner(index);
    let up = cross(towards, right);
    let position = towards + (right * at.x + up * at.y) * size;
    return point(position * 100.0, colour, vec2f(at.x, -at.y) * 0.5 + 0.5);
}

// The tangents of half of 3, 1.8028 and 1 degrees.
const GLOW = 0.026186;
const SUN = 0.015734;
const MOON = 0.0087269;

// 0 the glow, 1 the sun, 2 the moon.
@vertex
fn vertex_disc(@builtin(vertex_index) index: u32, @builtin(instance_index) number: u32) -> Point {
    let sun = open.to_sun_low.xyz;
    let colour = open.sun_disc_glow.rgb;
    switch number {
        case 0u: {
            let right = normalize(cross(vec3f(0.0, 1.0, 0.0), sun));
            return disc(sun, right, GLOW, colour * open.sun_disc_glow.w, index);
        }
        case 1u: {
            let right = normalize(cross(vec3f(0.0, 1.0, 0.0), sun));
            return disc(sun, right, SUN, colour, index);
        }
        default: {
            let moon = open.to_moon_thinned.xyz;
            return disc(moon, open.moon_right.xyz, MOON, open.moon_disc_fog.rgb, index);
        }
    }
}

@fragment
fn fragment_disc(input: Point) -> @location(0) vec4f {
    let texel = textureSample(picture, texture_sampler, input.uv);
    return vec4f(texel.rgb * input.colour * clear_of_fog(input.position), 1.0);
}

@vertex
fn vertex_star(@location(0) star: vec3f, @location(1) colour: vec3f) -> Point {
    let towards = mat3x3f(open.stars[0].xyz, open.stars[1].xyz, open.stars[2].xyz) * star;
    return point(towards * 100.0, colour, vec2f(0.0));
}

@fragment
fn fragment_star(input: Point) -> @location(0) vec4f {
    // None shines through the ground.
    if input.position.y < 0.0 {
        discard;
    }
    return vec4f(input.colour * clear_of_fog(input.position), 1.0);
}

// The clouds over all of the screen.
@vertex
fn vertex_clouds(@builtin(vertex_index) index: u32) -> Point {
    let at = corner(index);
    return Point(vec4f(at, 0.0, 1.0), vec3f(0.0), vec3f(0.0), vec2f(at.x, -at.y) * 0.5 + 0.5);
}

@fragment
fn fragment_clouds(input: Point) -> @location(0) vec4f {
    return textureSampleLevel(picture, texture_sampler, input.uv, 0.0);
}
