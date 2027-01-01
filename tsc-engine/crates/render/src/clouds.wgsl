// The cloud layers of the open sky, drawn into a picture of their own, and as seen from the sun for
// their shadows. Follows `frame.wgsl` and `terms.wgsl`. Colours leave multiplied by their alpha.

const PI = 3.14159265;
// Metres, to the poles.
const EARTH = 6356752.3;

struct Layer {
    // Where the middle of its base is in the world, and the side of the square it repeats over.
    place: vec3f,
    size: f32,
    to_light: vec3f,
    alpha: f32,
    // On clouds.
    light: vec3f,
    density: f32,
    ambient: vec3f,
    thickness: f32,
    // Of the pieces of heaps: how much light they give on, the optical depth of a metre, how much
    // ambient light reaches them, and how much brighter they get upwards.
    albedo: f32,
    depth: f32,
    ambient_share: f32,
    gradient: f32,
    // How far the boards have turned, radians.
    spin: f32,
    // How thick the air is, per metre.
    haze: f32,
    // How light a shadow is: 0 is black.
    shadow: f32,
    // The squares along a sheet.
    squares: u32,
}

// One heap.
struct Heap {
    // From the middle of the layer's base.
    place: vec3f,
    piece: f32,
    size: vec3f,
}

@group(2) @binding(0) var<uniform> layer: Layer;
@group(2) @binding(1) var<storage, read> heaps: array<Heap>;
@group(2) @binding(2) var layer_map: texture_2d<f32>;
// The logarithms of how droplets scatter light by its angle, once in the first row and twice in the
// second, and after them what many times takes: `phase.rs`.
@group(2) @binding(3) var scatter_map: texture_2d<f32>;

// What a pixel's camera is at, in the world. Good to a centimetre or so, which will do up there.
fn eye() -> vec3f {
    return vec3f(vec2f(frame.eye_tile).x * 1024.0, 0.0, vec2f(frame.eye_tile).y * 1024.0) + frame.eye;
}

// How much lower the earth's curve puts what is this far away.
fn sunk(across: vec2f) -> f32 {
    return EARTH - sqrt(EARTH * EARTH - min(dot(across, across), 1e12));
}

fn seen_through_air(distance: f32) -> f32 {
    let thick = min(distance * layer.haze, 1.0);
    return exp(-thick * thick);
}

// Heaps, as boards that face the camera.

struct Board {
    @builtin(position) clip: vec4f,
    @location(0) colour: vec4f,
    @location(1) at: vec2f,
}

// The light that gets to a place in a heap, of all the light there is: less the further it has come
// through the ellipsoid that the heap fills.
fn reaching(place: vec3f, size: vec3f) -> f32 {
    const REACH = 1800.0;
    let axes = vec3f(size.x / 2.0, size.y, size.z / 2.0);
    let p = place / axes;
    let d = layer.to_light / axes;
    let a = dot(d, d);
    let b = dot(p, d);
    let inside = b * b - a * (dot(p, p) - 1.0);
    if inside < 0.0 {
        return 1.0;
    }
    return 1.0 - saturate((sqrt(inside) - b) / a / REACH);
}

@vertex
fn vertex_heap(
    @builtin(vertex_index) index: u32,
    @location(0) place: vec3f,
    @location(1) turn_scale: vec2f,
    @location(2) number: u32,
) -> Board {
    const FLATTENED = 0.8;
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    let corner = corners[index];
    let heap = heaps[number];
    let camera = eye();
    var centre = layer.place + heap.place - camera;
    centre = vec3f(centre.x - layer.size * round(centre.x / layer.size), centre.y,
        centre.z - layer.size * round(centre.z / layer.size));
    centre.y -= sunk(centre.xz);
    let edge = layer.size / 2.0 - max(abs(centre.x), abs(centre.z));
    let position = centre + place;
    let distance = length(position);
    let view = position / max(distance, 1e-3);

    // Every other board turns the other way.
    let turn = turn_scale.x + layer.spin * sign(turn_scale.y);
    let half = heap.piece * 1.4142 * abs(turn_scale.y);
    let turned = vec2f(corner.x * cos(turn) - corner.y * sin(turn),
        corner.x * sin(turn) + corner.y * cos(turn));
    let offset = turned * vec2f(half, half * FLATTENED);
    let at = position + frame.camera_right * offset.x + frame.camera_up * offset.y;
    var clip = frame.view_projection * vec4f(at, 1.0);
    clip.z = 0.0;

    let depth = layer.depth * heap.piece;
    let along = dot(view, layer.to_light);
    let phase = 0.75 * (1.0 + along * along);
    let light = layer.light * (reaching(place, heap.size) * depth * layer.albedo / (4.0 * PI));
    let uneven = fract(abs(place.x + place.y + place.z) / 100.0);
    var colour = (light * phase + layer.ambient * layer.ambient_share) * (0.9 + 0.1 * uneven);
    colour *= 0.85 / max(max(max(colour.r, colour.g), colour.b), 0.85);
    let density = saturate(layer.density);
    colour *= 1.0 - 0.1 * density * density * density;
    colour *= 1.0 + clamp(turned.y, -1.0, 1.0) * layer.gradient;

    let thick = min(distance * layer.haze, 1.0);
    colour = mix(sky_colour(view), colour, seen_through_air(distance));
    let near = saturate(distance / heap.piece);
    let alpha = layer.alpha * (1.0 - exp(-depth)) * saturate(edge / (0.1 * layer.size))
        * near * near * (1.0 - thick * thick);
    return Board(clip, vec4f(colour, alpha), corner);
}

// Round and soft.
fn puff(at: vec2f) -> f32 {
    let r = min(dot(at, at), 1.0);
    return 1.0 + r * (-22.0 + r * (17.0 - 4.0 * r)) / 9.0;
}

@fragment
fn fragment_heap(board: Board) -> @location(0) vec4f {
    let alpha = puff(board.at) * board.colour.a;
    return vec4f(board.colour.rgb * alpha, alpha);
}

@fragment
fn fragment_heap_shadow(board: Board) -> @location(0) vec4f {
    let alpha = puff(board.at) * board.colour.a;
    return vec4f(vec3f(layer.shadow * alpha), alpha);
}

// Sheets, which bend with the earth round the camera.

struct Sheet {
    @builtin(position) clip: vec4f,
    // Relative to the camera.
    @location(0) position: vec3f,
    // From the middle of the layer, metres.
    @location(1) place: vec2f,
    @location(2) sky: vec3f,
}

@vertex
fn vertex_sheet(@builtin(vertex_index) index: u32) -> Sheet {
    var corners = array<vec2u, 6>(
        vec2u(0u, 0u), vec2u(1u, 0u), vec2u(1u, 1u),
        vec2u(0u, 0u), vec2u(1u, 1u), vec2u(0u, 1u),
    );
    let square = index / 6u;
    let cell = vec2u(square % layer.squares, square / layer.squares) + corners[index % 6u];
    let across = (vec2f(cell) / f32(layer.squares) - 0.5) * layer.size;
    let camera = eye();
    let position = vec3f(across.x, layer.place.y - camera.y - sunk(across), across.y);
    var clip = frame.view_projection * vec4f(position, 1.0);
    clip.z = 0.0;
    return Sheet(clip, position, across + camera.xz - layer.place.xz, sky_colour(normalize(position)));
}

// Cirrus: a picture across the whole layer.
@fragment
fn fragment_veil(sheet: Sheet) -> @location(0) vec4f {
    let texel = textureSample(layer_map, texture_sampler, sheet.position.xz / layer.size + 0.5);
    let seen = exp(-length(sheet.position) * layer.haze);
    let light = saturate(layer.light + layer.ambient * 0.1);
    let alpha = texel.a * layer.alpha * seen;
    return vec4f(texel.rgb * mix(sheet.sky, light, seen) * alpha, alpha);
}

// Stratus: light scattered once, twice and many times between two levels.

// How high the top is above the base, metres.
fn height(place: vec2f) -> f32 {
    const REPEATS = 20000.0;
    const BULGE = 0.8;
    const SCUD = 300.0;
    let t = textureSample(layer_map, texture_sampler, place / REPEATS).r;
    if layer.density < 1.0 {
        let cover = pow(layer.density, 0.6);
        return layer.thickness * pow(max(t - (1.0 - cover), 0.0) / max(cover, 1e-3), BULGE);
    }
    let even = max(1.0 - SCUD / layer.thickness, 0.0);
    return layer.thickness * mix(even, 1.0, pow(t, BULGE));
}

const EXTINCTION = 0.04618;
// `stratus-extinction-factor`.
const FACTOR = 0.5;

fn left_after(depth: f32) -> f32 {
    return exp(-EXTINCTION * FACTOR * depth);
}

fn scattering(cosine: f32, row: i32) -> vec3f {
    let angle = acos(clamp(cosine, -1.0, 1.0)) / PI;
    return exp(textureLoad(scatter_map, vec2i(i32(angle * 1800.0 + 0.5), row), 0).rgb);
}

struct Scattered {
    // Of the sun's light, that which comes out on the side of the camera.
    sun: vec3f,
    // Of the light from the camera's side, and from the other.
    near: f32,
    far: f32,
}

// `up` is how steeply the camera looks and the light falls, `cosine` that of the angle between them.
fn stratus(height: f32, up: vec2f, cosine: f32, above: bool) -> Scattered {
    let depth = height / up.x;
    let way = height / up.y;
    let once = scattering(cosine, 0) * (1.7 * EXTINCTION);
    let twice = scattering(cosine, 1) * (EXTINCTION * EXTINCTION);
    var direct: f32;
    if above {
        direct = up.y / (up.x + up.y) * (1.0 - left_after(way + depth));
    } else {
        var apart = up.x - up.y;
        if abs(apart) < 1e-4 {
            apart = 1e-4;
        }
        // The same limit that both parts go to where they meet.
        direct = up.y / apart * (left_after(height / (up.y + apart)) - left_after(way));
    }

    let step = i32(acos(up.y) / PI * 10.0);
    let first = textureLoad(scatter_map, vec2i(2000 + step, 0), 0).rgb;
    let second = textureLoad(scatter_map, vec2i(2000 + step, 1), 0).rg;
    let b = first.x;
    let k = first.z;
    let t = second.x;
    let r = second.y;
    let through = 0.9961 / (height - (height - 1.0) * 0.9961) * (b + (1.0 - b) * exp(-first.y * height));
    let hk = height * k;
    let gone = exp(-2.0 * hk);
    var many: f32;
    if above {
        let back_once = 0.5 * r * (1.0 - gone);
        let back_twice = 0.5 * r * t * (1.0 - (2.0 * hk + 1.0) * gone);
        many = 1.0 - through - back_once - back_twice;
    } else {
        let on_once = t * hk * exp(-hk);
        let on_twice = 0.5 * t * t * hk * hk * exp(-hk)
            + 0.25 * r * r * (1.0 + (2.0 * hk - 1.0) * gone) * exp(-3.0 * hk);
        many = through - exp(-k * way) - on_once - on_twice;
    }
    let sun = (once + twice) * direct + many * up.y / (4.0 * PI * up.x);
    return Scattered(sun, 1.0 - through, through);
}

@fragment
fn fragment_deck(sheet: Sheet) -> @location(0) vec4f {
    let camera_up = layer.place.y - eye().y;
    let above = camera_up + layer.thickness <= 0.0;
    let distance = length(sheet.position);
    let view = sheet.position / distance;
    let height = height(sheet.place);
    let least = select(0.05, 0.1, above);
    let up = max(vec2f(abs(view.y), layer.to_light.y), vec2f(least));
    let through = left_after(height / up.x * select(0.15, 0.3, above) / FACTOR);
    let scattered = stratus(height, up, dot(view, layer.to_light), above);

    let sky = layer.ambient * 0.8;
    let dim = min(layer.density, 1.0);
    let ground = layer.ambient * exp(-dim * dim);
    var colour = scattered.sun * layer.light;
    if above {
        colour += scattered.near * sky + scattered.far * ground;
    } else {
        colour += through * layer.light + scattered.far * sky + scattered.near * ground;
    }
    colour = min(0.9 * pow(max(colour, vec3f(0.0)), vec3f(0.65)) * 1.1, vec3f(1.0));

    let thick = distance * layer.haze;
    let seen = exp(-thick * thick);
    let out = length(sheet.position.xz) / (layer.size / 2.0);
    let fade = exp(-3.0 * out * out * out) * layer.alpha;
    let alpha = (1.0 - through) * fade * select(seen, 1.0, above);
    return vec4f(mix(frame.fog_colour, colour, seen) * alpha, alpha);
}

@fragment
fn fragment_deck_shadow(sheet: Sheet) -> @location(0) vec4f {
    let slant = max(layer.to_light.y, 0.05);
    let alpha = (1.0 - left_after(height(sheet.place) / slant * 0.15 / FACTOR)) * layer.alpha;
    return vec4f(vec3f(layer.shadow * alpha), alpha);
}
