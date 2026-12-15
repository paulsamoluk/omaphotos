struct HorizUniforms {
    display_size: vec2<f32>,
    dst_size: vec2<f32>,
    raw_size: vec2<f32>,
    filter_mode: u32,
    linear_light: u32,
    orientation: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(0)
var<uniform> u: HorizUniforms;

@group(0) @binding(1)
var src_tex: texture_2d<f32>;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOutput {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    var out: VertexOutput;
    let p = pos[idx];
    out.clip_position = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

const PI: f32 = 3.14159265358979323846;

fn srgb_to_linear_ch(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn srgb_to_linear(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        srgb_to_linear_ch(rgb.r),
        srgb_to_linear_ch(rgb.g),
        srgb_to_linear_ch(rgb.b),
    );
}

fn cubic_bc(x_in: f32, b: f32, c: f32) -> f32 {
    let x = abs(x_in);
    let x2 = x * x;
    let x3 = x2 * x;
    if (x < 1.0) {
        return ((12.0 - 9.0 * b - 6.0 * c) * x3
              + (-18.0 + 12.0 * b + 6.0 * c) * x2
              + (6.0 - 2.0 * b)) / 6.0;
    } else if (x < 2.0) {
        return ((-b - 6.0 * c) * x3
              + (6.0 * b + 30.0 * c) * x2
              + (-12.0 * b - 48.0 * c) * x
              + (8.0 * b + 24.0 * c)) / 6.0;
    }
    return 0.0;
}

fn sinc(x: f32) -> f32 {
    if (abs(x) < 1e-5) {
        return 1.0;
    }
    let px = PI * x;
    return sin(px) / px;
}

fn lanczos3(x_in: f32) -> f32 {
    let x = abs(x_in);
    if (x >= 3.0) {
        return 0.0;
    }
    return sinc(x) * sinc(x / 3.0);
}

fn eval_kernel(x: f32, mode: u32) -> f32 {
    switch (mode) {
        case 1u: { return cubic_bc(x, 0.0, 0.5); }
        case 2u: { return lanczos3(x); }
        case 3u: { return cubic_bc(x, 0.33333334, 0.33333334); }
        default: { return max(0.0, 1.0 - abs(x)); }
    }
}

fn kernel_radius(mode: u32) -> f32 {
    if (mode == 2u) {
        return 3.0;
    }
    return 2.0;
}

fn orient_to_raw(coord: vec2<i32>, dw: i32, dh: i32, orientation: u32) -> vec2<i32> {
    let x = clamp(coord.x, 0, dw - 1);
    let y = clamp(coord.y, 0, dh - 1);
    switch (orientation) {
        case 2u: { return vec2<i32>(dw - 1 - x, y); }
        case 3u: { return vec2<i32>(dw - 1 - x, dh - 1 - y); }
        case 4u: { return vec2<i32>(x, dh - 1 - y); }
        case 5u: { return vec2<i32>(y, x); }
        case 6u: { return vec2<i32>(y, dw - 1 - x); }
        case 7u: { return vec2<i32>(dh - 1 - y, dw - 1 - x); }
        case 8u: { return vec2<i32>(dh - 1 - y, x); }
        default: { return vec2<i32>(x, y); }
    }
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let dw = i32(u.display_size.x);
    let dh = i32(u.display_size.y);
    let max_raw = vec2<i32>(i32(u.raw_size.x) - 1, i32(u.raw_size.y) - 1);

    let dst_coord = in.uv * u.dst_size;
    let y = clamp(i32(floor(dst_coord.y)), 0, dh - 1);

    let scale = max(1.0, u.display_size.x / max(u.dst_size.x, 1.0));
    let src_x = dst_coord.x * scale - 0.5;
    let base_x = i32(floor(src_x));

    let base_r = kernel_radius(u.filter_mode);
    // Cap 1D tap half-radius at 32 (65 taps 1D = handles up to 10x downscale cleanly)
    let r = min(i32(ceil(base_r * scale)), 32);
    let use_linear = u.linear_light != 0u;

    var acc = vec3<f32>(0.0);
    var w_sum = 0.0;

    for (var dx = -r; dx <= r; dx = dx + 1) {
        let tx = base_x + dx;
        let dist = (f32(tx) - src_x) / scale;
        let w = eval_kernel(dist, u.filter_mode);
        if (w != 0.0) {
            let raw_c = clamp(orient_to_raw(vec2<i32>(tx, y), dw, dh, u.orientation), vec2<i32>(0, 0), max_raw);
            var rgb = textureLoad(src_tex, raw_c, 0).rgb;
            if (use_linear) {
                rgb = srgb_to_linear(rgb);
            }
            acc += rgb * w;
            w_sum += w;
        }
    }

    let result = select(acc, acc / w_sum, abs(w_sum) > 1e-6);
    // Preserve full 16-bit float precision (including slight negative Lanczos lobes) for Pass 2
    return vec4<f32>(result, 1.0);
}
