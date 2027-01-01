// The colour of the open sky, which `SkyTerms::colour` of the `atmosphere` crate explains. Follows
// `frame.wgsl`.

struct OpenSky {
    // Towards the sun and the moon, and how far the sun's sky is Perez's and how thin the air is.
    to_sun_low: vec4f,
    to_moon_thinned: vec4f,
    // The sky straight up by each: chromaticity and light; how closed the clouds are, and what
    // the eye makes of daylight.
    sun_overcast: vec4f,
    moon_day: vec4f,
    // A to E of Perez, for x, y and the light.
    perez: array<vec4f, 5>,
    sun_scale: vec4f,
    moon_scale: vec4f,
    // A to I of Hosek and Wilkie, for X, Y and Z.
    hosek: array<vec4f, 9>,
    radiances: vec4f,
    // What the eye makes of what its rods see.
    night: vec4f,
    // The colours of the discs; how strong the sun's glow is, and how far fog reaches into the sky.
    sun_disc_glow: vec4f,
    moon_disc_fog: vec4f,
    // Which way the moon's picture has its right.
    moon_right: vec4f,
    // From directions among the stars.
    stars: array<vec4f, 3>,
    // The sun on the screen in clip space, and in w the screen's shape.
    flare: vec4f,
}

@group(1) @binding(0) var<uniform> open: OpenSky;

fn perez_shape(up: f32, cosine: f32) -> vec3f {
    let angle = acos(cosine);
    let height = 1.0 + open.perez[0].xyz * exp(open.perez[1].xyz / up);
    return height * (1.0 + open.perez[2].xyz * exp(open.perez[3].xyz * angle)
        + open.perez[4].xyz * cosine * cosine);
}

fn hosek_light(up: f32, cosine: f32) -> vec3f {
    let angle = acos(cosine);
    let shape = &open.hosek;
    let h = (*shape)[7].xyz;
    let i = (*shape)[8].xyz;
    let haze = (1.0 + cosine * cosine) / pow(1.0 + i * i - 2.0 * i * cosine, vec3f(1.5));
    return open.radiances.xyz
        * (1.0 + (*shape)[0].xyz * exp((*shape)[1].xyz / (up + 0.01)))
        * ((*shape)[2].xyz + (*shape)[3].xyz * exp((*shape)[4].xyz * angle)
            + (*shape)[5].xyz * cosine * cosine + (*shape)[6].xyz * haze + h * sqrt(up));
}

// From chromaticity and light to XYZ.
fn xyz_of(sky: vec3f) -> vec3f {
    if sky.y <= 0.0 || sky.z <= 0.0 {
        return vec3f(0.0);
    }
    return vec3f(sky.x, sky.y, 1.0 - sky.x - sky.y) * (sky.z / sky.y * 1000.0);
}

fn finished(colour: vec3f) -> vec3f {
    let lifted = colour - min(min(min(colour.r, colour.g), colour.b), 0.0);
    let most = max(max(max(lifted.r, lifted.g), lifted.b), 1.0);
    return pow(lifted / most, vec3f(1.0 / 2.4));
}

// The colour of the sky towards a unit vector.
fn sky_colour(direction: vec3f) -> vec3f {
    let up = max(direction.y, 0.01);
    let towards = vec3f(direction.x, up, direction.z);
    let low = open.to_sun_low.w;
    let overcast = open.sun_overcast.w;
    let from_sun = clamp(dot(towards, open.to_sun_low.xyz), -1.0, 1.0);
    var sun = vec3f(0.0);
    if low < 1.0 {
        let whole = hosek_light(up, from_sun);
        let sum = whole.x + whole.y + whole.z;
        sun = vec3f(whole.xy / sum, whole.y * open.to_moon_thinned.w) * (1.0 - low);
    }
    if low > 0.0 {
        sun += perez_shape(up, from_sun) * open.sun_scale.xyz * open.sun_overcast.xyz * low;
    }
    let even_sun = vec3f(0.31, 0.316, open.sun_overcast.z * (1.0 + 2.0 * up) / 3.0);
    var light = xyz_of(mix(sun, even_sun, overcast));
    if open.moon_day.z > 0.0 {
        let from_moon = clamp(dot(towards, open.to_moon_thinned.xyz), -1.0, 1.0);
        let moon = perez_shape(up, from_moon) * open.moon_scale.xyz * open.moon_day.xyz;
        let even_moon = vec3f(0.31, 0.316, open.moon_day.z * (1.0 + 2.0 / 3.0 * up));
        light += xyz_of(mix(moon, even_moon, overcast));
    }
    let rods = max(dot(light, vec3f(-0.702, 1.039, 0.433)), 0.0);
    let seen = open.night.xyz * rods + light * open.moon_day.w;
    return finished(vec3f(
        dot(seen, vec3f(3.240479, -1.53715, -0.498535)),
        dot(seen, vec3f(-0.969256, 1.875992, 0.041556)),
        dot(seen, vec3f(0.055648, -0.204043, 1.057311)),
    ));
}
