// Set for materials whose pixels are dropped by their alpha.
override CUT_OUT: bool = true;
// Set if they are dropped sample by sample instead, by the alpha of the colour.
override SOFT: bool = false;

struct Material {
    specular_power: f32,
    specular_exponent: f32,
    // How strongly the surroundings show in the surface.
    reflection: f32,
    // Pixels with alpha at or below this are dropped. Negative to keep all.
    alpha_test: f32,
    // 1 if the texture's alpha scales the highlight or reflection, otherwise 0.
    highlight_mask: f32,
    reflection_mask: f32,
    // Texture widths and heights per second.
    scroll: vec2f,
}

@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var first_map: texture_2d<f32>;
// Normal map or light map.
@group(1) @binding(2) var second_map: texture_2d<f32>;

struct VertexIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv0: vec2f,
    @location(3) uv1: vec2f,
    @location(4) tangent: vec3f,
    @location(5) colour: vec4f,
    // The node's axes and origin, relative to the camera.
    @location(6) axis_x: vec4f,
    @location(7) axis_y: vec4f,
    @location(8) axis_z: vec4f,
    @location(9) origin: vec4f,
    // Where in `lamp_list` its lamps begin, and how many there are.
    @location(10) lamps: vec2u,
}

struct VertexOut {
    @builtin(position) clip: vec4f,
    // Relative to the camera, so also the direction of view.
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) tangent: vec3f,
    @location(3) uv0: vec2f,
    @location(4) uv1: vec2f,
    @location(5) colour: vec4f,
    @location(6) @interpolate(flat) lamps: vec2u,
    // For wires, in metres: the place across the wire, its radius and the size of a pixel there.
    @location(7) wire: vec3f,
}

// `position` is relative to the camera.
fn place(in: VertexIn, position: vec3f, normal: vec3f) -> VertexOut {
    var out: VertexOut;
    out.clip = frame.view_projection * vec4f(position, 1.0);
    out.position = position;
    out.normal = to_world(in, normal);
    out.tangent = to_world(in, in.tangent);
    // Textures repeat, so whole steps can go before they cost precision.
    out.uv0 = in.uv0 + fract(frame.time * material.scroll);
    out.uv1 = in.uv1;
    out.colour = in.colour;
    out.lamps = in.lamps;
    out.wire = vec3f(0.0);
    return out;
}

fn to_world(in: VertexIn, direction: vec3f) -> vec3f {
    return in.axis_x.xyz * direction.x + in.axis_y.xyz * direction.y + in.axis_z.xyz * direction.z;
}

fn own_position(in: VertexIn) -> vec3f {
    return to_world(in, in.position) + in.origin.xyz;
}

const UP = vec3f(0.0, 1.0, 0.0);

@vertex
fn vertex_mesh(in: VertexIn) -> VertexOut {
    return place(in, own_position(in), in.normal);
}

@vertex
fn vertex_plant(in: VertexIn) -> VertexOut {
    return place(in, own_position(in), UP);
}

@vertex
fn vertex_facing_camera(in: VertexIn) -> VertexOut {
    let offset = in.uv1.x * frame.camera_right + in.uv1.y * frame.camera_up;
    return place(in, own_position(in) + offset, UP);
}

@vertex
fn vertex_around_axis(in: VertexIn) -> VertexOut {
    let position = own_position(in);
    let side = cross(to_world(in, in.normal), position);
    // Looking straight along the axis there is no side to move to.
    let offset = in.uv1.x * side / max(length(side), 1e-6);
    return place(in, position + offset, UP);
}

@vertex
fn vertex_wire(in: VertexIn) -> VertexOut {
    let position = own_position(in);
    let along = to_world(in, in.normal);
    // The same all along a straight wire, also behind the camera.
    let square = cross(along, position);
    let side = square / max(length(square), 1e-6);
    let depth = (frame.view_projection * vec4f(position, 1.0)).w;
    let pixel = depth * frame.pixel;
    // A pixel wider on both sides, for the ones that it covers partly.
    let radius = abs(in.uv1.x);
    let across = sign(in.uv1.x) * (radius + max(pixel, 0.0));
    var out = place(in, position + side * across, UP);
    // How its surfaces face on average, and how much the one in view faces outwards.
    let towards_camera = cross(along, side);
    let round = towards_camera + side * sign(in.uv1.x);
    let normal = to_world(in, in.tangent) + round * in.uv1.y;
    out.normal = select(round, normal, dot(normal, normal) > 0.01);
    out.wire = vec3f(across, radius, pixel);
    return out;
}

// How much of a pixel shows of a cut-out surface, set by `diffuse_texel`.
var<private> shown: f32 = 1.0;

// A soft edge, one pixel wide, where the alpha crosses the test. It stays centred on the test, so
// that a surface is as full as with the test alone, and see-through texels do not lend their colour.
fn part_shown(alpha: f32) -> f32 {
    let over = alpha - material.alpha_test;
    return saturate(over / max(fwidth(alpha), 1e-3) + 0.5);
}

fn alpha_out(alpha: f32) -> f32 {
    return select(alpha, shown, SOFT);
}

fn diffuse_texel(in: VertexOut) -> vec4f {
    let texel = textureSample(first_map, texture_sampler, in.uv0);
    if SOFT {
        shown = part_shown(texel.a);
    } else if CUT_OUT && texel.a <= material.alpha_test {
        discard;
    }
    return texel;
}

// The mirrored surroundings: a fixed picture, scaled by the game's "global light colour": the ambient
// light plus the one light in use (sun or moon) divided by 1.33, at most 1. So it darkens at night.
fn surroundings(direction: vec3f) -> vec3f {
    let global_light = min(frame.ambient + frame.sun_colour / 1.33, vec3f(1.0));
    return textureSample(surroundings_map, texture_sampler, direction).rgb * global_light;
}

fn highlight(view: vec3f, normal: vec3f) -> f32 {
    let half_way = normalize(frame.sun_direction - view);
    // `max` because 0 to the power 0 is not defined.
    return material.specular_power
        * pow(max(dot(half_way, normal), 1e-4), material.specular_exponent);
}

fn glossy(texel: vec4f, normal: vec3f, position: vec3f, lamps: vec2u) -> vec3f {
    let view = normalize(position);
    var colour = diffuse(texel.rgb, normal, 1.0, position, lamps);
    if material.specular_exponent > 0.0 {
        // No highlight on the side facing away from the sun.
        colour += mix(1.0, texel.a, material.highlight_mask) * highlight(view, normal)
            * saturate(16.0 * sunlight(normal)) * frame.sun_colour;
        colour += mix(1.0, texel.a, material.highlight_mask) * material.specular_power
            * lampshine(position, normal, view, material.specular_exponent, lamps);
    }
    let reflection = mix(1.0, texel.a, material.reflection_mask) * material.reflection;
    return colour + reflection * surroundings(reflect(view, normal));
}

@fragment
fn fragment_lit(in: VertexOut) -> @location(0) vec4f {
    let texel = diffuse_texel(in);
    let colour = diffuse(texel.rgb, normalize(in.normal), 1.0, in.position, in.lamps);
    return vec4f(fogged(colour, in.position), alpha_out(texel.a));
}

@fragment
fn fragment_light_mapped(in: VertexOut) -> @location(0) vec4f {
    let texel = diffuse_texel(in);
    let openness = textureSample(second_map, texture_sampler, in.uv1).r;
    let colour = diffuse(texel.rgb, normalize(in.normal), openness, in.position, in.lamps);
    return vec4f(fogged(colour, in.position), alpha_out(texel.a));
}

@fragment
fn fragment_wire(in: VertexOut) -> @location(0) vec4f {
    let texel = textureSample(first_map, texture_sampler, in.uv0);
    let colour = diffuse(texel.rgb, normalize(in.normal), 1.0, in.position, in.lamps);
    // In pixels: how much of this one lies between the wire's edges.
    let pixel = max(in.wire.z, 1e-6);
    let at = in.wire.x / pixel;
    let radius = in.wire.y / pixel;
    let covered = saturate(min(at + 0.5, radius) - max(at - 0.5, -radius));
    return vec4f(fogged(colour, in.position), covered);
}

@fragment
fn fragment_unlit(in: VertexOut) -> @location(0) vec4f {
    let colour = diffuse_texel(in) * in.colour;
    return vec4f(fogged(colour.rgb, in.position), alpha_out(colour.a));
}

@fragment
fn fragment_unlit_decal(in: VertexOut) -> @location(0) vec4f {
    let texel = diffuse_texel(in);
    return vec4f(fogged(texel.rgb, in.position), alpha_out(texel.a));
}

@fragment
fn fragment_glossy(in: VertexOut) -> @location(0) vec4f {
    let texel = diffuse_texel(in);
    let colour = glossy(texel, normalize(in.normal), in.position, in.lamps);
    return vec4f(fogged(colour, in.position), alpha_out(1.0));
}

@fragment
fn fragment_bumped(in: VertexOut) -> @location(0) vec4f {
    let texel = diffuse_texel(in);
    let bump = textureSample(second_map, texture_sampler, in.uv1).xyz * 2.0 - 1.0;
    let up = normalize(in.normal);
    let across = cross(in.tangent, up);
    let along = cross(up, across);
    var normal = up;
    // A missing tangent would make this NaN.
    if dot(across, across) > 1e-12 {
        normal = normalize(bump.x * normalize(along) + bump.y * normalize(across) + bump.z * up);
    }
    let colour = glossy(texel, normal, in.position, in.lamps);
    return vec4f(fogged(colour, in.position), alpha_out(1.0));
}

@fragment
fn fragment_glass(in: VertexOut) -> @location(0) vec4f {
    let texel = diffuse_texel(in);
    let normal = normalize(in.normal);
    let view = normalize(in.position);
    let light = frame.ambient
        + (sunlight(normal) + highlight(view, normal)) * frame.sun_colour
        + lamplight(in.position, normal, in.lamps);
    // Seen at a shallow angle, glass reflects more and lets less through.
    let mirror = 0.3 + 0.4 * pow(1.0 - abs(dot(view, normal)), 5.0);
    let colour = mix(texel.rgb * light, surroundings(reflect(view, normal)), mirror);
    return vec4f(fogged(colour, in.position), mix(texel.a, 1.0, mirror));
}
