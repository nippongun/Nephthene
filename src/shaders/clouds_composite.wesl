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
import bevy_pbr::atmosphere::{bindings::{atmosphere, view}, functions::{uv_to_ray_direction, sample_sky_view_lut, direction_world_to_atmosphere}};
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import super::clouds_common::{Clouds, phase, atmo_transmittance, air_segment};

@group(1) @binding(0) var cloud: texture_2d<f32>;
@group(1) @binding(1) var cloud_sampler: sampler;
@group(1) @binding(2) var flash: texture_2d<f32>;
@group(1) @binding(3) var cloud_t: texture_2d<f32>;
@group(1) @binding(4) var<uniform> u: Clouds;
// The high layer's tile (nephthene_core::high_layer::field): R the cirrus field, G the altocumulus field, each uniform on 0..1; repeating sampler.
@group(1) @binding(5) var high_tex: texture_2d<f32>;
@group(1) @binding(6) var high_sampler: sampler;

// Ray / sphere intersection (near, far) as clouds_march.wesl `sphere`; (-1, -1) when it misses.
fn sphere(o: vec3<f32>, d: vec3<f32>, r: f32) -> vec2<f32> {
    let b = dot(o, d);
    let c = (length(o) - r) * (length(o) + r);
    let h = b * b - c;
    if h < 0.0 { return vec2(-1.0); }
    let s = sqrt(h);
    return vec2(-b - s, -b + s);
}

// The high cloud layer (clouds.high): one thin sheet on the shell at high_alt, its light as exposed colour for the ray `d`.
// Single scattering with the cumulus's phase: the sun's and moon's colour through the transmittance LUT to the shell, plus half the sky ambient
// (the cumulus's own ambient weight), times the sheet's opacity 1 - exp(-od), then the air between the eye and the shell. It is evaluated here, at full
// resolution and without the march's jitter, and added behind the cumulus: its light times what the cumulus lets through. The sun's light is scaled by clouds.high.gain, not the cumulus's light_gain.
// ponytail: no shadow on the ground or on the cumulus, and no self-shadowing or multiple scattering in the sheet (it is thin); upgrade: carry
// the sheet's opacity into the shadow cookie (clouds_shadow.wesl) and into the cumulus's light march (clouds_march.wesl `body_light`).
fn high_layer(d: vec3<f32>) -> vec3<f32> {
    let R = atmosphere.inner_radius;
    let rh = R + u.high_alt;
    let o = vec3(0.0, R + max(view.world_position.y, 0.0), 0.0);
    let re = length(o);
    // Below the layer only, and not for a ray that meets the ground first.
    if re >= rh || sphere(o, d, R).x > 0.0 { return vec3(0.0); }
    let t = sphere(o, d, rh).y;
    if t <= 0.0 { return vec3(0.0); }
    let p = o + d * t;
    // The field in the wind's frame: the cirrus is compressed along the wind, so its blobs come out stretched into streaks (none for the cellular field).
    // The drift is the cumulus's (wind) times high_wind: another speed.
    let w = u.street_dir;
    let n = vec2(-w.y, w.x);
    let q = view.world_position.xz + p.xz + u.wind * u.high_wind + u.high_offset;
    let s = mix(u.high_stretch, 1.0, u.high_mode);
    let wd = mix(u.high_width, 1.0, u.high_mode);
    let uv = (w * (dot(q, w) / s) + n * (dot(q, n) / wd)) / u.high_tile;
    let f = textureSampleLevel(high_tex, high_sampler, uv, 0.0).rg;
    // The side of a cell that faces away from the sun (altocumulus, mode 1): the cell field read high_shade_m toward the sun is higher there (the cell
    // rises away from the sun on its lit side and toward it on its shaded side), as a share of the cloud part of the field. Zero under the sun (no horizontal direction).
    let sx = u.sun_dir.xz / max(length(u.sun_dir.xz), 1e-3);
    let uv_s = uv + (w * (dot(sx, w) / s) + n * (dot(sx, n) / wd)) * (u.high_shade_m / u.high_tile);
    let shade = u.high_mode * u.high_shade * saturate((textureSampleLevel(high_tex, high_sampler, uv_s, 0.0).g - f.g) / max(u.high_cover, 1e-3));
    // The field is uniform on 0..1 over its material (the whole sky for the first version's field), so its top `coverage` share is cloud.
    // ponytail: the 0.1 floor on cos(zenith) (the sheet's slant path stops growing near the horizon) is look shaping, untuned; the ramp width is clouds.high.edge_soft.
    let dens = smoothstep(0.0, u.high_soft, saturate((mix(f.r, f.g, u.high_mode) - (1.0 - u.high_cover)) / max(u.high_cover, 1e-3)));
    let a = 1.0 - exp(-u.high_od * dens / max(dot(d, p / rh), 0.1));
    if a <= 0.0 { return vec3(0.0); }
    var sd = vec3(0.0);
    if dot(u.sun_color, u.sun_color) > 0.0 { sd += u.sun_color * atmo_transmittance(rh, dot(p / rh, u.sun_dir)) * phase(u, dot(d, u.sun_dir), 1.0); }
    if dot(u.moon_color, u.moon_color) > 0.0 { sd += u.moon_color * atmo_transmittance(rh, dot(p / rh, u.moon_dir)) * phase(u, dot(d, u.moon_dir), 1.0); }
    // Sky ambient as the cumulus takes it: the mean of 5 up-taps of the sky-view LUT at the eye.
    var l_top = sample_sky_view_lut(re, direction_world_to_atmosphere(vec3(0.0, 1.0, 0.0)));
    for (var k = 0u; k < 4u; k++) {
        let az = f32(k) * 1.5707963;
        l_top += sample_sky_view_lut(re, direction_world_to_atmosphere(vec3(0.866 * cos(az), 0.5, 0.866 * sin(az))));
    }
    l_top *= 0.2;
    let t_air = air_segment(re, dot(d, o / re), t, u.air_guard);
    return (sd * u.high_gain * (1.0 - shade) + 0.5 * l_top * u.ambient_scale) * a * t_air * view.exposure;
}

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
    let alpha = select(c.a, 1.0, c.a >= u.opaque_alpha);
    // The high layer behind the cumulus (clouds.high): added, times the cumulus's remaining transmittance.
    var rgb = c.rgb;
    if u.high_on != 0u { rgb += (1.0 - alpha) * high_layer(uv_to_ray_direction(in.uv)); }
    return Out(with_flash(vec4(rgb, alpha), f), depth);
}
