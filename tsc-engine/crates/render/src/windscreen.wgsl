// The water on a pane of glass: a grid of cells that it moves through, and how its surface tilts.
// What the original's `WGEDensityGrid.fx` does (spec: `windscreen-rain.md`). In a cell: how much
// water there is, then its speed in cells a step, from 0 for -1 to 1 for 1.

struct Pane {
    // The axes of the glass's model in the world.
    axis_x: vec4f,
    axis_y: vec4f,
    axis_z: vec4f,
    // Of gravity and the air, for each unit of mass.
    force: vec4f,
    // Of each blade: the least and the greatest place it had since the last step, and the last.
    blade_a: vec4f,
    blade_b: vec4f,
    density: f32,
    evaporation: f32,
    has_mask: u32,
    has_normals: u32,
}

@group(0) @binding(0) var<uniform> pane: Pane;
@group(0) @binding(1) var water: texture_2d<f32>;
// 1 less what lands, and a random number.
@group(0) @binding(2) var landing: texture_2d<f32>;
@group(0) @binding(3) var mask: texture_2d<f32>;
@group(0) @binding(4) var normals: texture_2d<f32>;

const GRID = 512;
// How much of the water goes along.
const SHARE = 0.95;
// How much water likes to go where more is.
const WET = 4.0;
const STRAY = 0.3;
const NEIGHBOURS = array<vec2i, 8>(
    vec2i(-1, -1), vec2i(-1, 0), vec2i(-1, 1), vec2i(0, -1),
    vec2i(0, 1), vec2i(1, -1), vec2i(1, 0), vec2i(1, 1),
);

@vertex
fn vertex_screen(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
}

struct Landing {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) cell: vec4f,
}

// One cell in which something else lands than before.
@vertex
fn vertex_land(@location(0) at: vec2u, @location(1) cell: vec4f) -> Landing {
    let place = (vec2f(at) + 0.5) / f32(GRID) * 2.0 - 1.0;
    return Landing(vec4f(place.x, -place.y, 0.0, 1.0), cell);
}

@fragment
fn fragment_land(in: Landing) -> @location(0) vec4f {
    return in.cell;
}

// The texel of a picture of any size at the middle of a cell.
fn at_cell(picture: texture_2d<f32>, cell: vec2i) -> vec4f {
    let size = textureDimensions(picture);
    let place = (vec2f(cell) + 0.5) / f32(GRID) * vec2f(size);
    return textureLoad(picture, min(vec2u(place), size - 1u), 0);
}

// Where each blade is as it passes a cell. Both bytes full is never, which comes out below 0.
fn passed(cell: vec2i) -> vec2f {
    let texel = at_cell(mask, cell);
    let low = 255.0 / 65534.0;
    let high = 256.0 * 255.0 / 65534.0;
    return vec2f(1.0 - (texel.r * low + texel.g * high), 1.0 - (texel.b * low + texel.a * high));
}

fn is_wiped(place: f32, blade: vec4f) -> bool {
    return place >= blade.x && place <= blade.y;
}

// What gathers in a cell because a blade has just passed the one beside it.
fn gathered(place: f32, blade: vec4f, random: f32) -> f32 {
    if place > 0.0 && abs(place - blade.z) < 0.001 {
        return min(0.07, 0.1 * pane.density) * random * (blade.y - blade.x);
    }
    return 0.0;
}

fn unit(direction: vec3f) -> vec3f {
    let size = length(direction);
    return select(vec3f(0.0), direction / max(size, 1e-20), size > 1e-20);
}

@fragment
fn fragment_move(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let cell = vec2i(position.xy);
    let nothing = vec4f(0.0, 0.5, 0.5, 0.0);
    var normal = vec4f(0.0, 0.0, 1.0, 1.0);
    if pane.has_normals != 0u {
        let texel = at_cell(normals, cell);
        normal = vec4f(texel.xyz * 2.0 - 1.0, texel.a);
    }
    // What is not all glass is a frame that water does not cross.
    if normal.a < 1.0 {
        return nothing;
    }
    if pane.has_mask != 0u {
        let places = passed(cell);
        if is_wiped(places.x, pane.blade_a) || is_wiped(places.y, pane.blade_b) {
            return nothing;
        }
    }

    let own = textureLoad(water, cell, 0);
    let fresh = textureLoad(landing, cell, 0);
    var mass = own.r;
    var speed = own.gb * 2.0 - 1.0;
    let leaves = saturate(length(speed));
    mass -= leaves * mass * SHARE;
    speed -= leaves * speed;
    mass += 1.0 - fresh.r;

    // It comes from the cells beside this one that run towards it.
    var liking = vec2f(0.0);
    var neighbours = NEIGHBOURS;
    // Blades that stand still gather nothing.
    let sweeps = pane.has_mask != 0u
        && (pane.blade_a.y > pane.blade_a.x || pane.blade_b.y > pane.blade_b.x);
    for (var number = 0; number < 8; number++) {
        let offset = neighbours[number];
        let beside = cell + offset;
        if any(beside < vec2i(0)) || any(beside >= vec2i(GRID)) {
            continue;
        }
        let other = textureLoad(water, beside, 0);
        let its_speed = other.gb * 2.0 - 1.0;
        let comes = 1.0 - saturate(length(vec2f(offset) + its_speed));
        mass += comes * other.r * SHARE;
        speed += comes * its_speed;
        liking += vec2f(offset) * comes * max(mass - other.r, 0.0) * WET * SHARE;
        if sweeps {
            let places = passed(beside);
            mass += gathered(places.x, pane.blade_a, fresh.g);
            mass += gathered(places.y, pane.blade_b, fresh.g);
        }
    }
    let angle = fresh.g * 3.14159 * 2.0;
    liking += STRAY * vec2f(sin(angle), cos(angle));

    let own_normal = unit(normal.xyz);
    let out = pane.axis_x.xyz * own_normal.x + pane.axis_y.xyz * own_normal.y
        + pane.axis_z.xyz * own_normal.z;
    let force = pane.force.xyz * mass;
    let along = force - out * dot(force, out);
    // Glass that lies level has neither.
    let right = unit(cross(vec3f(0.0, 1.0, 0.0), out));
    let up = unit(cross(out, right));
    var push = vec2f(dot(right, along), dot(up, along)) + liking;
    push.y = -push.y;
    // What moves already is held less.
    let holds = select(6.0, 1.5, length(speed) > 0.2);
    if length(push) > holds {
        speed += push / max(mass, 1e-20);
    } else {
        speed = vec2f(0.0);
    }
    mass = max(mass - max(pane.evaporation, 0.0), 0.0);
    speed = floor(clamp(speed, vec2f(-1.0), vec2f(1.0)) + 0.5);
    return vec4f(mass, (speed + 1.0) * 0.5, 0.0);
}

// How much the water stands out of the glass in a cell.
fn height(cell: vec2i) -> f32 {
    let mass = textureLoad(water, min(cell, vec2i(GRID - 1)), 0).r * 3.0;
    return mass + select(0.0, 0.2, mass > 0.0);
}

@fragment
fn fragment_tilt(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let cell = vec2i(position.xy);
    let here = height(cell);
    let right = height(cell + vec2i(1, 0));
    let below = height(cell + vec2i(0, 1));
    let across = height(cell + vec2i(1, 1));
    let falls = vec2f((here - right) + (below - across), (below - here) + (across - right)) / 2.0;
    var normal = vec3f(0.0, 0.0, 1.0);
    if max(abs(falls.x), abs(falls.y)) >= 0.01 {
        normal = vec3f(falls, 1.0);
    }
    return vec4f(normalize(normal) * 0.5 + 0.5, 0.0);
}

// What is behind the glass goes back into the scene.
@group(0) @binding(0) var behind: texture_2d<f32>;

@fragment
fn fragment_copy(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return textureLoad(behind, vec2i(at.xy), 0);
}
