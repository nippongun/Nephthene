// clouds composite: blends the march buffer (premultiplied, see clouds_march.wesl) as a Transparent3d item. Its fragment depth is the
// cloud's front (the march's transmittance-weighted depth `t`), depth-tested per MSAA sample: a cloud in front of terrain covers it,
// terrain in front of a cloud hides it, and the sky (the cleared far plane) always takes it. With no cloud depth (t 0) or
// clouds.over_terrain off, the depth is the far plane, so only sky samples take cloud (the old rule). Colour is bilinear, depth nearest
// (R32Float, unfilterable), as clouds_shaft_comp.wesl. The march fills one pixel of each update_div block per frame, so one texel's
// depth belongs to whichever pixel was marched: with clouds.depth_nearest the test takes the nearest cloud front over the 3x3 texels
// around the pixel. The colour already ends at the terrain along each pixel's own ray, so a nearer depth only lets that colour through;
// a farther depth from another pixel of the block failed the test on this pixel's nearer terrain, so bare terrain showed through the
// cloud in 8 px steps (and moved with the 4x4 offset each frame). The lightning light on the clouds is added from its own low-res march target,
// never through the history.
// Poster (clouds.poster): the buffer holds the sun's share of the light (premultiplied) in place of the light. The resolved opacity is
// thresholded here, at full resolution, over a ramp poster_aa_px pixels wide (fwidth): a hard silhouette whose edge moves as smoothly
// as the temporally resolved, bilinearly upsampled opacity, where a threshold in the march would crawl with its per-frame jitter.
import bevy_pbr::atmosphere::{bindings::view, functions::uv_to_ray_direction};
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import super::clouds_common::Clouds;

@group(1) @binding(0) var cloud: texture_2d<f32>;
@group(1) @binding(1) var cloud_sampler: sampler;
@group(1) @binding(2) var flash: texture_2d<f32>;
@group(1) @binding(3) var cloud_t: texture_2d<f32>;
@group(1) @binding(4) var<uniform> u: Clouds;

// The cloud plus the lightning light: additive, alpha unchanged (layout_pins checks this form).
fn with_flash(c: vec4<f32>, f: vec4<f32>) -> vec4<f32> {
    return vec4(c.rgb + f.rgb, c.a);
}

// Poster tone for a lit share (0 shade .. 1 sunlit), the view ray and the unit direction to the sun, all world space; exposed linear
// colour, opaque. A host paints its own tones by replacing this function's text (it runs in uniform control flow, so fwidth works).
fn poster_color(lit: f32, ray: vec3<f32>, to_sun: vec3<f32>) -> vec3<f32> { return vec3(lit); }

struct Out {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn main(in: FullscreenVertexOutput) -> Out {
    let c = textureSampleLevel(cloud, cloud_sampler, in.uv, 0.0);
    // Lightning light (clouds_march.wesl MarchOut.flash), added this frame: additive, alpha unchanged.
    let f = textureSampleLevel(flash, cloud_sampler, in.uv, 0.0);
    let dim = vec2<i32>(textureDimensions(cloud_t));
    // Texel i holds render pixel i * march_div + offset (clouds_march.wesl); the render size is not always a multiple of march_div.
    let lp = clamp(vec2<i32>(in.uv * vec2(u.full_w, u.full_h) / u.march_div), vec2(0), dim - 1);
    var t = textureLoad(cloud_t, lp, 0).r;
    if u.depth_nearest != 0u {
        for (var dy = -1; dy <= 1; dy++) {
            for (var dx = -1; dx <= 1; dx++) {
                let s = textureLoad(cloud_t, clamp(lp + vec2(dx, dy), vec2(0), dim - 1), 0).r;
                if s > 0.0 && (t <= 0.0 || s < t) { t = s; }
            }
        }
    }
    var depth = 0.0;
    if u.over_terrain != 0u && t > 0.0 {
        let clip = view.clip_from_world * vec4(view.world_position + uv_to_ray_direction(in.uv) * t, 1.0);
        depth = clip.z / clip.w;
    }
    if u.poster != 0u {
        let a = saturate((c.a - u.poster_edge) / max(fwidth(c.a) * u.poster_aa_px, 1e-6) + 0.5);
        // The lit share from four bilinear taps poster_lit_blur texels out (a tent over the texels around): each resolved texel keeps
        // light-march noise, which a tone boundary would show as grain. The silhouette keeps the sharp opacity.
        let o = u.poster_lit_blur / vec2<f32>(textureDimensions(cloud));
        let b = textureSampleLevel(cloud, cloud_sampler, in.uv + o, 0.0) + textureSampleLevel(cloud, cloud_sampler, in.uv - o, 0.0)
            + textureSampleLevel(cloud, cloud_sampler, in.uv + vec2(o.x, -o.y), 0.0) + textureSampleLevel(cloud, cloud_sampler, in.uv + vec2(-o.x, o.y), 0.0);
        let lit = saturate(b.r / max(b.a, 1e-6));
        return Out(with_flash(vec4(poster_color(lit, uv_to_ray_direction(in.uv), u.sun_dir) * a, a), f * a), depth);
    }
    // Opaque to the sun disc: the resolved opacity stays a little under 1, and the disc's light is far above the sky's
    // (clouds.opaque_alpha). The colour is premultiplied already; only what shows through is cut.
    return Out(with_flash(vec4(c.rgb, select(c.a, 1.0, c.a >= u.opaque_alpha)), f), depth);
}
