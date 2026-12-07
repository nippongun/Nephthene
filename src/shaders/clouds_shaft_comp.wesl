// rain-shaft composite: draws the resolved half-res shaft buffer as a Transparent3d item right after the cloud composite.
// Its fragment depth is the shaft's first sample (`t_front`, clouds_shaft.wesl), so nearer terrain/objects occlude it per MSAA sample
// and farther ones are dimmed by it, as when the march ran in this pass. Colour is a 5 x 5 binomial of bilinear taps `blur` half-res texels apart
// (1 keeps the taps' footprints tiling; wider spacing leaves a lattice), so the march's per-texel jitter averages out and the edges soften; depth is the nearest
// shaft depth among 3 x 3 texels of the footprint (R32Float, unfilterable).
import bevy_pbr::atmosphere::{bindings::view, functions::uv_to_ray_direction};
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Blur { blur: f32 }

@group(1) @binding(0) var col: texture_2d<f32>;
@group(1) @binding(1) var tf: texture_2d<f32>;
@group(1) @binding(2) var smp: sampler;
@group(1) @binding(3) var<uniform> sh: Blur;

struct Out {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn main(in: FullscreenVertexOutput) -> Out {
    let dim = vec2<i32>(textureDimensions(tf));
    let fd = vec2<f32>(dim);
    var t = 0.0;
    var c = vec4(0.0);
    if sh.blur <= 0.0 {
        t = textureLoad(tf, clamp(vec2<i32>(in.uv * fd), vec2(0), dim - 1), 0).r;
        c = textureSampleLevel(col, smp, in.uv, 0.0);
    } else {
        let step = sh.blur / fd;
        var w5 = array<f32, 5>(1.0, 4.0, 6.0, 4.0, 1.0);
        for (var j = -2; j <= 2; j++) {
            for (var i = -2; i <= 2; i++) {
                c += w5[i + 2] * w5[j + 2] / 256.0 * textureSampleLevel(col, smp, in.uv + vec2<f32>(f32(i), f32(j)) * step, 0.0);
            }
        }
        for (var j = -1; j <= 1; j++) {
            for (var i = -1; i <= 1; i++) {
                let tn = textureLoad(tf, clamp(vec2<i32>((in.uv + vec2<f32>(f32(i), f32(j)) * 2.0 * step) * fd), vec2(0), dim - 1), 0).r;
                if tn > 0.0 && (t <= 0.0 || tn < t) { t = tn; }
            }
        }
    }
    if t <= 0.0 { discard; }
    let d = uv_to_ray_direction(in.uv);
    let clip = view.clip_from_world * vec4(view.world_position + d * t, 1.0);
    return Out(c, clip.z / clip.w);
}
