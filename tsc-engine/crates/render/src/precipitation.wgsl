
struct Precipitation {
    offset: vec3f,
    half_box: f32,
    heading: vec3f,
    min_pixels: f32,
    size: vec2f,
    alpha: vec2f,
    uv: vec4f,
    shelter: vec3f,
    // 0 streak, 1 flake, 2 picture.
    shape: u32,
    sides: array<vec4f, 3>,
}

@group(1) @binding(0) var<uniform> rain: Precipitation;
@group(1) @binding(1) var picture: texture_2d<f32>;

struct Corner {
    @builtin(position) position: vec4f,
    // Across and up the quad, -1 to 1.
    @location(0) at: vec2f,
    @location(1) uv: vec2f,
    @location(2) colour: vec4f,
    // Relative to the camera.
    @location(3) place: vec3f,
}

// Three numbers from 0 to 1 for each particle.
fn scatter(particle: u32) -> vec3f {
    var v = vec3u(particle, particle * 7u + 1u, particle * 13u + 5u) * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3u(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3f(v >> vec3u(8u)) / 16777216.0;
}

@vertex
fn vertex(@builtin(vertex_index) index: u32, @builtin(instance_index) particle: u32) -> Corner {
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    let corner = corners[index];
    let centre = (fract(scatter(particle) + rain.offset) - 0.5) * 2.0 * rain.half_box;
    let away = max(length(centre), 0.001);
    let pixels = rain.min_pixels * frame.pixel * away;
    var across = frame.camera_right;
    var up = frame.camera_up;
    var size = rain.size;
    var fade = 1.0;
    if rain.shape == 0u {
        up = rain.heading;
        let side = cross(up, centre);
        if length(side) > 0.001 {
            across = normalize(side);
        }
        size.y = max(size.y, pixels);
        // A line thinner than a pixel is drawn a pixel wide and fainter.
        let width = max(size.x, frame.pixel * away);
        fade = max(size.x / width, 0.6);
        size.x = width;
    } else if rain.shape == 1u {
        size = max(size, vec2f(pixels));
    }
    let position = centre + (across * corner.x * size.x + up * corner.y * size.y) * 0.5;

    var out: Corner;
    out.position = frame.view_projection * vec4f(position, 1.0);
    out.place = position;
    out.at = corner;
    out.uv = mix(rain.uv.xy, rain.uv.zw, corner * 0.5 + 0.5);
    // ASSUMPTION(Q130): lit by the ambient light and half the sun or moon, and fogged like the rest.
    let lit = clamp(frame.ambient + 0.5 * frame.sun_colour, vec3f(0.0), vec3f(1.0));
    let fogged = 1.0 - exp(-frame.fog_density * away);
    let colour = mix(lit, frame.fog_colour, fogged);
    // Nothing right in front of the eye, and none popping at the box's faces.
    let close = smoothstep(0.3, 1.5, away);
    let edge = 1.0 - smoothstep(0.7, 1.0, away / rain.half_box);
    let alpha = mix(rain.alpha.y, rain.alpha.x, corner.y * 0.5 + 0.5);
    out.colour = vec4f(colour, alpha * fade * close * edge);
    return out;
}

@fragment
fn fragment(corner: Corner) -> @location(0) vec4f {
    let sampled = textureSample(picture, texture_sampler, corner.uv);
    // Each pixel, as a sheet of drops is far wider than a vehicle's wall is thick.
    let off = corner.place - rain.shelter;
    let inside = max(
        max(abs(dot(off, rain.sides[0].xyz)), abs(dot(off, rain.sides[1].xyz))),
        abs(dot(off, rain.sides[2].xyz)),
    );
    if inside < 1.0 {
        discard;
    }
    var colour = corner.colour;
    if rain.shape == 0u {
        colour.a *= 1.0 - abs(corner.at.x);
        colour.a *= 1.0 - corner.at.y * corner.at.y;
    } else if rain.shape == 1u {
        colour.a *= 1.0 - smoothstep(0.3, 1.0, length(corner.at));
    } else {
        colour *= sampled;
    }
    return colour;
}
