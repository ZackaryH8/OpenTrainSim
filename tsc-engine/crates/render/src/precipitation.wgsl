
struct Kind {
    bottom: vec3f,
    alpha_bottom: f32,
    top: vec3f,
    alpha_top: f32,
    across: vec3f,
    // 1 for the SilverLining library's, 0 for the game's own.
    library: f32,
    flat_offset: vec4f,
    uv: vec4f,
    colour: vec4f,
}

@group(1) @binding(0) var<uniform> kinds: array<Kind, 160>;
@group(1) @binding(1) var picture: texture_2d<f32>;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) colour: vec4f,
}

@vertex
fn vertex(
    @builtin(vertex_index) index: u32,
    @location(0) place: vec3f,
    @location(1) number: u32,
) -> Corner {
    var corners = array<vec2f, 6>(
        vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0),
        vec2f(0.0, 0.0), vec2f(1.0, 1.0), vec2f(0.0, 1.0),
    );
    let corner = corners[index];
    let kind = kinds[min(number, 159u)];
    let offset = mix(kind.flat_offset.xy, kind.flat_offset.zw, corner);
    let position = place
        + mix(kind.bottom, kind.top, corner.y)
        + kind.across * (corner.x * 2.0 - 1.0)
        + frame.camera_right * offset.x + frame.camera_up * offset.y;

    // Without fog, as in the original (spec: environment, "Rain and snow").
    let lights = frame.sun_colour + frame.fill_colours[0] + frame.fill_colours[1];
    let game = frame.ambient + lights * frame.reflection_share;
    let lit = saturate(select(game, frame.ambient + frame.sun_colour, kind.library > 0.5));
    // The game's own are whole up to 35.8 m and gone at 40 m.
    let faded = saturate((1600.0 - dot(place, place)) / 320.0);
    let alpha = mix(kind.alpha_bottom, kind.alpha_top, corner.y) * max(faded, kind.library);

    var out: Corner;
    out.position = frame.view_projection * vec4f(position, 1.0);
    out.uv = mix(kind.uv.xy, kind.uv.zw, corner);
    out.colour = vec4f(lit * kind.colour.rgb, alpha);
    return out;
}

@fragment
fn fragment(corner: Corner) -> @location(0) vec4f {
    return textureSample(picture, texture_sampler, corner.uv) * corner.colour;
}
