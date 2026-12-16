struct Uniforms {
    viewport_size: vec2<f32>, // Physical pixel dimensions of the photo widget
    image_size: vec2<f32>,    // Display image dimensions (after EXIF orientation)
    raw_size: vec2<f32>,      // Raw uploaded texture dimensions
    horiz_size: vec2<f32>,    // Pass-1 intermediate texture dimensions (target_w, display_h)
    pan: vec2<f32>,           // Pan offset in physical pixels
    cursor_phys: vec2<f32>,   // Cursor position in physical pixels inside widget
    zoom: f32,                // Physical pixels per source texel (1.0 = exact 1:1)
    filter_mode: u32,         // 0 = Bilinear, 1 = Catmull-Rom, 2 = Lanczos-3, 3 = Mitchell
    linear_light: u32,        // 0 = sRGB space, 1 = Linear-light resampling
    sharpen: f32,             // 0.0..1.0 CAS-inspired output micro-sharpening
    compare_baseline: u32,    // 1 = force Bilinear + sRGB + no sharpen (full-frame A/B compare)
    target_is_srgb: u32,      // 1 if render target format is *Srgb
    use_two_pass: u32,        // 1 if Pass-1 horizontal texture is valid & should be used
    split_enabled: u32,       // 1 = Split-screen wipe active (left = tuned, right = baseline)
    split_x: f32,             // Normalized 0.0..1.0 horizontal wipe position
    loupe_enabled: u32,       // 1 = 1:1 physical-pixel circular loupe under cursor
    loupe_radius: f32,        // Loupe radius in physical pixels
    orientation: u32,         // EXIF orientation (1..=8), applied zero-copy on GPU
    bg_color: vec4<f32>,      // Darkroom canvas background color (in sRGB)
    accent_color: vec4<f32>,  // Accent color for split divider / loupe ring (in sRGB)
    focus_peaking: u32,       // 1 = Real-time sensor-level Focus Peaking overlay
    clipping_overlay: u32,    // 1 = Highlight (red) / Shadow (blue) clipping overlay
    show_crop_guides: u32,    // 1 = Show crop dim + rule-of-thirds overlay (in Edit tab)
    _pad1: u32,
    edit_tone: vec4<f32>,     // (exposure, contrast, highlights, shadows)
    edit_color: vec4<f32>,    // (temperature, tint, saturation, vignette)
    edit_curve: vec4<f32>,    // (curve_shadows, curve_midtones, curve_highlights, straighten_rad)
    edit_crop: vec4<f32>,     // (crop_x, crop_y, crop_w, crop_h) normalized 0..1
};

@group(0) @binding(0)
var<uniform> u: Uniforms;

@group(0) @binding(1)
var photo_tex: texture_2d<f32>;

@group(0) @binding(2)
var horiz_tex: texture_2d<f32>;

@group(0) @binding(3)
var photo_sampler_linear: sampler;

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

fn linear_to_srgb_ch(c: f32) -> f32 {
    let x = clamp(c, 0.0, 1.0);
    if (x <= 0.0031308) {
        return x * 12.92;
    }
    return 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}

fn srgb_to_linear(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        srgb_to_linear_ch(rgb.r),
        srgb_to_linear_ch(rgb.g),
        srgb_to_linear_ch(rgb.b),
    );
}

fn linear_to_srgb(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        linear_to_srgb_ch(rgb.r),
        linear_to_srgb_ch(rgb.g),
        linear_to_srgb_ch(rgb.b),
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

fn orient_to_raw_i32(coord: vec2<i32>) -> vec2<i32> {
    let dw = i32(u.image_size.x);
    let dh = i32(u.image_size.y);
    let x = clamp(coord.x, 0, dw - 1);
    let y = clamp(coord.y, 0, dh - 1);
    let max_raw = vec2<i32>(i32(u.raw_size.x) - 1, i32(u.raw_size.y) - 1);
    var rc: vec2<i32>;
    switch (u.orientation) {
        case 2u: { rc = vec2<i32>(dw - 1 - x, y); }
        case 3u: { rc = vec2<i32>(dw - 1 - x, dh - 1 - y); }
        case 4u: { rc = vec2<i32>(x, dh - 1 - y); }
        case 5u: { rc = vec2<i32>(y, x); }
        case 6u: { rc = vec2<i32>(y, dw - 1 - x); }
        case 7u: { rc = vec2<i32>(dh - 1 - y, dw - 1 - x); }
        case 8u: { rc = vec2<i32>(dh - 1 - y, x); }
        default: { rc = vec2<i32>(x, y); }
    }
    return clamp(rc, vec2<i32>(0, 0), max_raw);
}

fn orient_to_raw_uv(img_pos: vec2<f32>) -> vec2<f32> {
    let dw = u.image_size.x;
    let dh = u.image_size.y;
    let x = img_pos.x;
    let y = img_pos.y;
    var raw_pos: vec2<f32>;
    switch (u.orientation) {
        case 2u: { raw_pos = vec2<f32>(dw - x, y); }
        case 3u: { raw_pos = vec2<f32>(dw - x, dh - y); }
        case 4u: { raw_pos = vec2<f32>(x, dh - y); }
        case 5u: { raw_pos = vec2<f32>(y, x); }
        case 6u: { raw_pos = vec2<f32>(y, dw - x); }
        case 7u: { raw_pos = vec2<f32>(dh - y, dw - x); }
        case 8u: { raw_pos = vec2<f32>(dh - y, x); }
        default: { raw_pos = vec2<f32>(x, y); }
    }
    return raw_pos / u.raw_size;
}

fn fetch_src_texel(coord: vec2<i32>, use_linear: bool) -> vec3<f32> {
    let raw_c = orient_to_raw_i32(coord);
    let rgb = textureLoad(photo_tex, raw_c, 0).rgb;
    if (use_linear) {
        return srgb_to_linear(rgb);
    }
    return rgb;
}

fn sample_bilinear_src(img_pos: vec2<f32>, use_linear: bool) -> vec3<f32> {
    let uv = orient_to_raw_uv(img_pos);
    let rgb = textureSampleLevel(photo_tex, photo_sampler_linear, uv, 0.0).rgb;
    if (use_linear) {
        return srgb_to_linear(rgb);
    }
    return rgb;
}

/// Pass-2 vertical 1D exact resampler reading from the Pass-1 Rgba16Float horizontal texture.
fn sample_two_pass_vertical(img_pos: vec2<f32>, mode: u32) -> vec3<f32> {
    let downscale = max(1.0, 1.0 / max(u.zoom, 0.01));
    let base_r = kernel_radius(mode);
    let r = min(i32(ceil(base_r * downscale)), 32);

    let hx_f = (img_pos.x / u.image_size.x) * u.horiz_size.x - 0.5;
    let hx0 = clamp(i32(floor(hx_f)), 0, i32(u.horiz_size.x) - 1);
    let hx1 = clamp(hx0 + 1, 0, i32(u.horiz_size.x) - 1);
    let fx = clamp(hx_f - floor(hx_f), 0.0, 1.0);

    let src_y = img_pos.y - 0.5;
    let base_y = i32(floor(src_y));
    let max_y = i32(u.horiz_size.y) - 1;

    var acc = vec3<f32>(0.0);
    var w_sum = 0.0;

    for (var dy = -r; dy <= r; dy = dy + 1) {
        let ty = base_y + dy;
        let dist_y = (f32(ty) - src_y) / downscale;
        let wy = eval_kernel(dist_y, mode);
        if (wy != 0.0) {
            let cy = clamp(ty, 0, max_y);
            let s0 = textureLoad(horiz_tex, vec2<i32>(hx0, cy), 0).rgb;
            let s1 = textureLoad(horiz_tex, vec2<i32>(hx1, cy), 0).rgb;
            let sample_rgb = mix(s0, s1, fx);
            acc += sample_rgb * wy;
            w_sum += wy;
        }
    }

    if (abs(w_sum) > 1e-6) {
        return acc / w_sum;
    }
    return textureLoad(horiz_tex, vec2<i32>(hx0, clamp(base_y, 0, max_y)), 0).rgb;
}

/// Exact 2D resampler for 1:1 or upscaling (zoom >= 1.0, small 4x4 or 6x6 footprint).
fn sample_upscale_2d(img_pos: vec2<f32>, mode: u32, use_linear: bool) -> vec3<f32> {
    if (mode == 0u) {
        return sample_bilinear_src(img_pos, use_linear);
    }

    let center_texel = img_pos - vec2<f32>(0.5, 0.5);
    let base_i = vec2<i32>(floor(center_texel));
    let r_i = i32(kernel_radius(mode));

    var acc = vec3<f32>(0.0);
    var w_sum = 0.0;

    for (var dy = -r_i + 1; dy <= r_i; dy = dy + 1) {
        let ty = base_i.y + dy;
        let wy = eval_kernel(f32(ty) - center_texel.y, mode);
        if (wy == 0.0) {
            continue;
        }
        for (var dx = -r_i + 1; dx <= r_i; dx = dx + 1) {
            let tx = base_i.x + dx;
            let wx = eval_kernel(f32(tx) - center_texel.x, mode);
            let w = wx * wy;
            if (w != 0.0) {
                acc += fetch_src_texel(vec2<i32>(tx, ty), use_linear) * w;
                w_sum += w;
            }
        }
    }

    if (abs(w_sum) > 1e-6) {
        return acc / w_sum;
    }
    return sample_bilinear_src(img_pos, use_linear);
}

/// Smooth footprint-aware 4x4 supersampled downscaler used when fine horizon straightening
/// is active while zoomed out (zoom < 1.0), preventing aliasing / oversharpening.
fn sample_rotated_downscale(img_pos: vec2<f32>, use_linear: bool) -> vec3<f32> {
    let step_px = 1.0 / max(u.zoom, 0.04);
    var acc = vec3<f32>(0.0);
    var w_sum = 0.0;

    // 4x4 stratified taps spanning the physical pixel footprint [-0.55 .. +0.55]
    let offs = array<f32, 4>(-0.42, -0.14, 0.14, 0.42);
    let wts = array<f32, 4>(0.65, 1.0, 1.0, 0.65);

    for (var iy = 0; iy < 4; iy = iy + 1) {
        for (var ix = 0; ix < 4; ix = ix + 1) {
            let p = straighten_pos(img_pos + vec2<f32>(offs[ix] * step_px, offs[iy] * step_px));
            let w = wts[ix] * wts[iy];
            acc += sample_bilinear_src(p, use_linear) * w;
            w_sum += w;
        }
    }
    return acc / max(w_sum, 1e-5);
}

fn apply_cas(center: vec3<f32>, img_pos: vec2<f32>, use_linear: bool, amount: f32) -> vec3<f32> {
    let step = 1.0 / max(u.zoom, 0.01);
    let n = sample_bilinear_src(img_pos + vec2<f32>(0.0, -step), use_linear);
    let s = sample_bilinear_src(img_pos + vec2<f32>(0.0,  step), use_linear);
    let w = sample_bilinear_src(img_pos + vec2<f32>(-step, 0.0), use_linear);
    let e = sample_bilinear_src(img_pos + vec2<f32>( step, 0.0), use_linear);

    let min_rgb = min(center, min(min(n, s), min(w, e)));
    let max_rgb = max(center, max(max(n, s), max(w, e)));

    let amp = clamp(
        min(min_rgb, vec3<f32>(1.0) - max_rgb) / max(max_rgb, vec3<f32>(1e-4)),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
    let w_amp = sqrt(amp);
    let peak = -mix(0.0, 0.20, amount);
    let weight = w_amp * peak;
    let rcp = 1.0 / (1.0 + 4.0 * weight);

    return clamp((center + (n + s + w + e) * weight) * rcp, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn encode_output(color: vec3<f32>, is_currently_linear: bool) -> vec4<f32> {
    var out_rgb = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    if (u.target_is_srgb != 0u) {
        if (!is_currently_linear) {
            out_rgb = srgb_to_linear(out_rgb);
        }
    } else {
        if (is_currently_linear) {
            out_rgb = linear_to_srgb(out_rgb);
        }
    }
    return vec4<f32>(out_rgb, 1.0);
}

fn luma_srgb(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn apply_inspection_overlays(color_in: vec3<f32>, is_linear: bool, img_pos: vec2<f32>) -> vec3<f32> {
    if (u.focus_peaking == 0u && u.clipping_overlay == 0u) {
        return color_in;
    }

    var srgb = select(color_in, linear_to_srgb(color_in), is_linear);

    // 1. Sensor-resolution Focus Peaking (emerald-cyan edge highlight)
    if (u.focus_peaking != 0u) {
        let base = vec2<i32>(floor(img_pos));
        let lc = luma_srgb(fetch_src_texel(base, false));
        let ln = luma_srgb(fetch_src_texel(base + vec2<i32>(0, -1), false));
        let ls = luma_srgb(fetch_src_texel(base + vec2<i32>(0,  1), false));
        let lw = luma_srgb(fetch_src_texel(base + vec2<i32>(-1, 0), false));
        let le = luma_srgb(fetch_src_texel(base + vec2<i32>( 1, 0), false));

        // High-frequency Laplacian + max local contrast on native camera pixels
        let lap = abs(4.0 * lc - (ln + ls + lw + le));
        let grad = max(max(abs(lc - ln), abs(lc - ls)), max(abs(lc - lw), abs(lc - le)));
        let sharpness = max(lap * 0.55, grad);
        let mask = smoothstep(0.11, 0.24, sharpness);
        if (mask > 0.01) {
            let peak_col = vec3<f32>(0.10, 0.95, 0.72);
            srgb = mix(srgb, peak_col, mask * 0.78);
        }
    }

    // 2. Highlight / Shadow Clipping ("Blinkies")
    if (u.clipping_overlay != 0u) {
        let max_ch = max(srgb.r, max(srgb.g, srgb.b));
        let min_ch = min(srgb.r, min(srgb.g, srgb.b));
        if (max_ch >= 0.992) {
            // Blown highlights -> crisp red warning
            srgb = mix(srgb, vec3<f32>(0.96, 0.20, 0.22), 0.85);
        } else if (max_ch <= 0.012 && min_ch <= 0.008) {
            // Crushed shadows -> crisp cobalt blue warning
            srgb = mix(srgb, vec3<f32>(0.18, 0.48, 0.98), 0.82);
        }
    }

    return select(srgb, srgb_to_linear(srgb), is_linear);
}

fn apply_curve_ch(v_in: f32, cs: f32, cm: f32, ch: f32) -> f32 {
    let v = clamp(v_in, 0.0, 1.0);
    let w_s = sin(clamp(v * 2.0, 0.0, 1.0) * PI);
    let w_m = sin(v * PI);
    let w_h = sin(clamp((v - 0.5) * 2.0, 0.0, 1.0) * PI);
    return clamp(v + cs * 0.35 * w_s + cm * 0.35 * w_m + ch * 0.35 * w_h, 0.0, 1.0);
}

fn apply_photo_edits(color_in: vec3<f32>, is_linear: bool, uv: vec2<f32>) -> vec3<f32> {
    let exp_ev = u.edit_tone.x;
    let contrast = u.edit_tone.y;
    let highlights = u.edit_tone.z;
    let shadows = u.edit_tone.w;
    let temp = u.edit_color.x;
    let tint = u.edit_color.y;
    let sat = u.edit_color.z;
    let vig = u.edit_color.w;
    let cs = u.edit_curve.x;
    let cm = u.edit_curve.y;
    let ch = u.edit_curve.z;

    let has_any = abs(exp_ev) > 0.001 || abs(contrast) > 0.001 || abs(highlights) > 0.001
        || abs(shadows) > 0.001 || abs(temp) > 0.001 || abs(tint) > 0.001
        || abs(sat) > 0.001 || abs(vig) > 0.001
        || abs(cs) > 0.001 || abs(cm) > 0.001 || abs(ch) > 0.001;
    if (!has_any) {
        return color_in;
    }

    // 1. Exposure & White Balance in linear light
    var lin = select(srgb_to_linear(color_in), color_in, is_linear);
    if (abs(exp_ev) > 0.001) {
        lin = lin * exp2(exp_ev);
    }
    if (abs(temp) > 0.001 || abs(tint) > 0.001) {
        let wb = vec3<f32>(
            1.0 + temp * 0.22 + tint * 0.06,
            1.0 - tint * 0.14,
            1.0 - temp * 0.22 + tint * 0.06,
        );
        lin = lin * max(wb, vec3<f32>(0.2));
    }

    // 2. Perceptual tone, curve, saturation & vignette in sRGB
    var srgb = linear_to_srgb(max(lin, vec3<f32>(0.0)));

    if (abs(highlights) > 0.001 || abs(shadows) > 0.001) {
        let luma = luma_srgb(srgb);
        let hi_mask = smoothstep(0.45, 0.98, luma);
        let sh_mask = 1.0 - smoothstep(0.02, 0.55, luma);
        srgb = clamp(srgb + vec3<f32>(hi_mask * highlights * 0.35 + sh_mask * shadows * 0.35), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if (abs(contrast) > 0.001) {
        srgb = clamp((srgb - vec3<f32>(0.5)) * (1.0 + contrast * 0.65) + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if (abs(cs) > 0.001 || abs(cm) > 0.001 || abs(ch) > 0.001) {
        srgb = vec3<f32>(
            apply_curve_ch(srgb.r, cs, cm, ch),
            apply_curve_ch(srgb.g, cs, cm, ch),
            apply_curve_ch(srgb.b, cs, cm, ch),
        );
    }

    if (abs(sat) > 0.001) {
        let l = luma_srgb(srgb);
        srgb = clamp(mix(vec3<f32>(l), srgb, 1.0 + sat), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if (abs(vig) > 0.001) {
        let crop_uv = (uv - u.edit_crop.xy) / max(u.edit_crop.zw, vec2<f32>(0.001));
        let dist = length((crop_uv - vec2<f32>(0.5)) * 1.41421356);
        let vmask = smoothstep(0.35, 1.15, dist);
        srgb = clamp(srgb * clamp(1.0 + vig * 0.65 * vmask, 0.12, 1.65), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    return select(srgb, srgb_to_linear(srgb), is_linear);
}

fn straighten_pos(pos: vec2<f32>) -> vec2<f32> {
    let angle = u.edit_curve.w;
    if (abs(angle) < 0.0005) {
        return pos;
    }
    let c = cos(angle);
    let s = sin(angle);
    let ar = u.image_size.x / max(u.image_size.y, 1.0);
    let scale = max(abs(c) + abs(s) * ar, abs(c) + abs(s) / max(ar, 0.01));
    let center = u.image_size * 0.5;
    let rel = (pos - center) / scale;
    let rot = vec2<f32>(rel.x * c + rel.y * s, -rel.x * s + rel.y * c);
    return clamp(rot + center, vec2<f32>(0.0), u.image_size - vec2<f32>(0.001));
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    if (u.image_size.x <= 0.0 || u.image_size.y <= 0.0) {
        return encode_output(u.bg_color.rgb, false);
    }

    let phys_pos = in.uv * u.viewport_size;

    // 1:1 Physical-Pixel Photographer's Loupe (circular magnifier centered at cursor)
    if (u.loupe_enabled != 0u && u.cursor_phys.x >= 0.0 && u.cursor_phys.y >= 0.0) {
        let delta = phys_pos - u.cursor_phys;
        let dist = length(delta);
        let r = u.loupe_radius;

        if (dist <= r + 3.0) {
            if (dist >= r - 2.0) {
                let border_alpha = 1.0 - smoothstep(r, r + 2.5, dist);
                let ring = mix(u.bg_color.rgb, u.accent_color.rgb, border_alpha);
                return encode_output(ring, false);
            }

            let cursor_img = (u.cursor_phys - u.viewport_size * 0.5 - u.pan) / u.zoom + u.image_size * 0.5;
            let loupe_img = cursor_img + delta;
            if (loupe_img.x >= 0.0 && loupe_img.y >= 0.0 && loupe_img.x < u.image_size.x && loupe_img.y < u.image_size.y) {
                let sample_pos = straighten_pos(loupe_img);
                let exact_coord = vec2<i32>(floor(sample_pos));
                var rgb = fetch_src_texel(exact_coord, false);
                rgb = apply_photo_edits(rgb, false, loupe_img / u.image_size);
                rgb = apply_inspection_overlays(rgb, false, sample_pos);
                return encode_output(rgb, false);
            } else {
                return encode_output(u.bg_color.rgb, false);
            }
        }
    }

    // Split-screen A/B wipe divider line
    if (u.split_enabled != 0u) {
        let split_px = u.split_x * u.viewport_size.x;
        if (abs(phys_pos.x - split_px) <= 1.25) {
            return encode_output(u.accent_color.rgb, false);
        }
    }

    let img_pos = (phys_pos - u.viewport_size * 0.5 - u.pan) / u.zoom + u.image_size * 0.5;

    if (img_pos.x < 0.0 || img_pos.y < 0.0 || img_pos.x > u.image_size.x || img_pos.y > u.image_size.y) {
        return encode_output(u.bg_color.rgb, false);
    }

    let img_uv = img_pos / u.image_size;
    let cx0 = u.edit_crop.x;
    let cy0 = u.edit_crop.y;
    let cx1 = u.edit_crop.x + u.edit_crop.z;
    let cy1 = u.edit_crop.y + u.edit_crop.w;
    let has_crop = cx0 > 0.002 || cy0 > 0.002 || cx1 < 0.998 || cy1 < 0.998;
    let inside_crop = img_uv.x >= cx0 && img_uv.x <= cx1 && img_uv.y >= cy0 && img_uv.y <= cy1;

    // Outside the Edit tab, cleanly hide cropped-out regions so you see the finished composition
    if (has_crop && u.show_crop_guides == 0u && !inside_crop) {
        return encode_output(u.bg_color.rgb, false);
    }

    let right_of_split = (u.split_enabled != 0u) && (in.uv.x > u.split_x);
    let is_baseline = (u.compare_baseline != 0u) || right_of_split;
    let mode = select(u.filter_mode, 0u, is_baseline);
    let use_linear = (!is_baseline) && (u.linear_light != 0u);
    let sharpen_amt = select(u.sharpen, 0.0, is_baseline);

    let sample_pos = select(straighten_pos(img_pos), img_pos, is_baseline);

    var color: vec3<f32>;
    if (is_baseline || mode == 0u) {
        color = sample_bilinear_src(sample_pos, use_linear);
    } else if (u.use_two_pass != 0u) {
        color = sample_two_pass_vertical(sample_pos, mode);
    } else if (u.zoom < 0.995) {
        color = sample_rotated_downscale(img_pos, use_linear);
    } else {
        color = sample_upscale_2d(sample_pos, mode, use_linear);
    }

    if (sharpen_amt > 0.001) {
        color = apply_cas(color, sample_pos, use_linear, sharpen_amt);
    }

    if (!is_baseline) {
        color = apply_photo_edits(color, use_linear, img_uv);
    }

    color = apply_inspection_overlays(color, use_linear, sample_pos);

    // Edit-mode crop dim + crisp border + subtle rule-of-thirds grid
    if (u.show_crop_guides != 0u && (has_crop || abs(u.edit_curve.w) > 0.0005)) {
        var srgb = select(color, linear_to_srgb(color), use_linear);
        if (!inside_crop) {
            srgb = srgb * 0.28;
        } else {
            let px_uv = vec2<f32>(1.0 / (u.image_size.x * u.zoom), 1.0 / (u.image_size.y * u.zoom));
            let near_border = abs(img_uv.x - cx0) <= px_uv.x * 1.5
                || abs(img_uv.x - cx1) <= px_uv.x * 1.5
                || abs(img_uv.y - cy0) <= px_uv.y * 1.5
                || abs(img_uv.y - cy1) <= px_uv.y * 1.5;
            if (near_border) {
                srgb = mix(srgb, u.accent_color.rgb, 0.9);
            } else {
                let cw = max(u.edit_crop.z, 0.001);
                let ch = max(u.edit_crop.w, 0.001);
                let t1x = cx0 + cw / 3.0;
                let t2x = cx0 + cw * 2.0 / 3.0;
                let t1y = cy0 + ch / 3.0;
                let t2y = cy0 + ch * 2.0 / 3.0;
                let on_third = abs(img_uv.x - t1x) <= px_uv.x * 0.85
                    || abs(img_uv.x - t2x) <= px_uv.x * 0.85
                    || abs(img_uv.y - t1y) <= px_uv.y * 0.85
                    || abs(img_uv.y - t2y) <= px_uv.y * 0.85;
                if (on_third) {
                    srgb = mix(srgb, vec3<f32>(1.0, 1.0, 1.0), 0.28);
                }
            }
        }
        return encode_output(srgb, false);
    }

    return encode_output(color, use_linear);
}
