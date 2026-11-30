// Draws a video frame from its three planes as ffmpeg gives them (yuv420p, BT.709, TV range),
// turning them into colors on the GPU. The picture keeps its 16:9 shape inside the widget.

struct Fit {
    // How much of the widget the picture covers, across and down (1 = all of it).
    scale: vec2<f32>,
    // 1 when the screen stores sRGB: the colors go out linear and the GPU encodes them.
    linear: f32,
    unused: f32,
}

@group(0) @binding(0) var<uniform> fit: Fit;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var luma: texture_2d<f32>;
@group(0) @binding(3) var blue: texture_2d<f32>;
@group(0) @binding(4) var red: texture_2d<f32>;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// Four corners as a triangle strip: top left, top right, bottom left, bottom right.
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Corner {
    let uv = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    var corner: Corner;
    corner.position = vec4<f32>(
        (uv.x * 2.0 - 1.0) * fit.scale.x,
        (1.0 - uv.y * 2.0) * fit.scale.y,
        0.0,
        1.0,
    );
    corner.uv = uv;
    return corner;
}

fn to_linear(color: vec3<f32>) -> vec3<f32> {
    let low = color / 12.92;
    let high = pow((color + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, color <= vec3<f32>(0.04045));
}

@fragment
fn fs_main(corner: Corner) -> @location(0) vec4<f32> {
    // TV range: luma from 16 to 235, the color differences from 16 to 240 around 128.
    let y = (textureSample(luma, smooth_sampler, corner.uv).r - 16.0 / 255.0) * (255.0 / 219.0);
    let cb = (textureSample(blue, smooth_sampler, corner.uv).r - 128.0 / 255.0) * (255.0 / 224.0);
    let cr = (textureSample(red, smooth_sampler, corner.uv).r - 128.0 / 255.0) * (255.0 / 224.0);
    // BT.709.
    var color = clamp(
        vec3<f32>(
            y + 1.5748 * cr,
            y - 0.187324 * cb - 0.468124 * cr,
            y + 1.8556 * cb,
        ),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
    if fit.linear > 0.5 {
        color = to_linear(color);
    }
    return vec4<f32>(color, 1.0);
}
