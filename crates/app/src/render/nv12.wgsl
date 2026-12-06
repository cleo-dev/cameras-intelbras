// NV12 -> RGB com ajustes locais (brilho, contraste, saturação, nitidez) e zoom por UV.

struct Params {
    uv_offset: vec2<f32>,
    uv_scale: vec2<f32>,
    tex_size: vec2<f32>,
    brightness: f32,
    contrast: f32,
    saturation: f32,
    sharpness: f32,
    full_range: f32,
    bt709: f32,
    srgb_out: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};

@group(0) @binding(0) var y_tex: texture_2d<f32>;
@group(0) @binding(1) var uv_tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    // Triângulo que cobre o viewport inteiro (o viewport = área da imagem na célula).
    var pts = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    let xy = pts[i];
    var o: VsOut;
    o.pos = vec4(xy, 0.0, 1.0);
    let t = vec2((xy.x + 1.0) * 0.5, (1.0 - xy.y) * 0.5);
    o.uv = p.uv_offset + t * p.uv_scale;
    return o;
}

fn luma(uv: vec2<f32>) -> f32 {
    return textureSample(y_tex, samp, uv).r;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / p.tex_size;
    let y0 = luma(in.uv);
    // Unsharp mask no plano Y com os 4 vizinhos.
    let blur = (luma(in.uv + vec2(texel.x, 0.0)) + luma(in.uv - vec2(texel.x, 0.0))
        + luma(in.uv + vec2(0.0, texel.y)) + luma(in.uv - vec2(0.0, texel.y))) * 0.25;
    let y_s = y0 + p.sharpness * (y0 - blur);
    let c = textureSample(uv_tex, samp, in.uv).rg;

    var yy: f32;
    var cb: f32;
    var cr: f32;
    if (p.full_range > 0.5) {
        yy = y_s;
        cb = c.x - 0.5;
        cr = c.y - 0.5;
    } else {
        yy = (y_s - 16.0 / 255.0) * (255.0 / 219.0);
        cb = (c.x - 128.0 / 255.0) * (255.0 / 224.0);
        cr = (c.y - 128.0 / 255.0) * (255.0 / 224.0);
    }

    let rgb601 = vec3(yy + 1.402 * cr, yy - 0.344136 * cb - 0.714136 * cr, yy + 1.772 * cb);
    let rgb709 = vec3(yy + 1.5748 * cr, yy - 0.1873 * cb - 0.4681 * cr, yy + 1.8556 * cb);
    var rgb = select(rgb601, rgb709, p.bt709 > 0.5);

    rgb = (rgb - 0.5) * p.contrast + 0.5 + p.brightness;
    let l = dot(rgb, vec3(0.2126, 0.7152, 0.0722));
    rgb = mix(vec3(l), rgb, p.saturation);
    rgb = clamp(rgb, vec3(0.0), vec3(1.0));

    if (p.srgb_out > 0.5) {
        rgb = pow(rgb, vec3(2.2));
    }
    return vec4(rgb, 1.0);
}
