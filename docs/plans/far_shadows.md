# Cloud shadows on far terrain (`clouds.shadow_far_m`)

Part of the cloud overhaul (docs/research/clouds_quality.md, docs/roadmap.md). Off by default (`shadow_far_m` 0): the pixels are those before it.

## How the cookie reaches surfaces today

- **The sun light.** `clouds.rs` `setup` puts a `DirectionalLightTexture` (the shown cookie, R8, `tiled: false`) on the sun. Bevy projects it
  through the light's own transform, so the plugin sets the light's translation and scale each frame (`drive`): the map covers the light
  plane within `shadow_half_m` (10 km) of the camera, snapped to texels. Outside it the light is unshadowed. Bevy takes **one** texture per
  light, so a second cookie cannot ride on the light.
- **The cookie's image.** `clouds_shadow.wesl` draws it band by band (`shadow_every` bands, one per frame) into a back image; a present pass
  (`clouds_shadow_present.wesl`) mixes the two latest finished cookies into the shown image every frame (decision 2026-11-06).
- **The fog pass** (`fog.wesl`, `FogParams.cookie`, binding 3) reads the shown cookie in `cloud_shadow(p)`: to shadow the air
  (`sky.cloud_shafts`: `shadowed()` samples the view ray below `clouds.bottom_m`) and to light the ground fog's sun term. `sky.sun_occlusion`
  is the switch for the first. Beyond the cookie `cloud_shadow` returns 1, so far air and far terrain are sunlit.
- **A host's material** sees the cookie only through Bevy's light (`StandardMaterial` and any `PbrMaterial` that takes the sun). A custom
  fragment shader that wants more has to bind the image itself.

## Design

A second cookie, same pass, same pipeline, coarser and wider.

- Config: `clouds.shadow_far_m` (half-width, 0 = off), `shadow_far_res` (512, startup), `shadow_far_every` (8 frames per cycle, one band per
  frame), `shadow_far_direct` (0.8: the share of a lit surface's colour that is direct sun), `shadow_far_blend` (0.2: the outer share of the
  near cookie's half-width over which the far one fades in). At 80 km and 512 px a texel is 312 m (the near one is 39 m).
- Draw: `clouds_march` draws band `frame % every` of the far cookie into `far_back` with the near cookie's shader and its own `ShadowGpu`
  uniform (origin snapped to far texels, the sun's right / up, the near samples and strength). At the start of a cycle `far_back` and
  `far_done` swap and `far_gpu` takes the frame the finished cookie was drawn at. Double-buffered like the near one; no present pass (a far
  texel is 312 m, the clouds move less than that in a cycle at the default wind).
- Read: `FogParams.cookie_far` is `far_done` (binding 9), `FogGpu` carries `sh_far_*` (tail fields). `cloud_shadow(p)` becomes
  `mix(near, far, w)` with `w = smoothstep(1 - blend, 1, max(|l.x|, |l.y|))`, `l` the near cookie's light-plane coordinate; the near cookie
  alone while `w` is 0 and when the far one is off, so the near field is unchanged. Consumers: the air's shadow (`shadowed`) and the fog sun term.
- **Surfaces.** The pass also shadows the surface itself, which the light cannot do beyond the near cookie. In `march_low` a surface pixel
  whose point lies in the fade or beyond loses `shadow_far_direct * w * (1 - far) * near` of its own light: the scene colour less the aerial
  in-scatter to it (that is shadowed by the air term), subtracted as the aerial correction is (`x_ap`). Pixels with cloud in front of them are
  masked as for the air term. Needs the fog pass running (`sky.sun_occlusion` and a terrain `Ground`, or ground fog on).
  Limits: no normal in this pass, so a slope already turned from the sun loses direct light it does not have (use `shadow_far_direct` to
  tune); it darkens the shown colour, not the lit sum, so a material's specular is dimmed with the rest.

## What a host adds for an exact result

The light's cookie cannot take the far image, so a host material that wants the true factor reads it itself. `CloudParams` (public) holds
`far_done` (the finished far cookie) and `far_gpu` (its `ShadowGpu`: `origin`, `right`, `up`, `half_m`). In the material's WGSL:
`let l = vec2(dot(p - origin, right), dot(p - origin, up)) / half_m; let t = textureSampleLevel(far, smp, vec2(0.5 - 0.5 * l.x, 0.5 + 0.5 * l.y), 0.0).r;`
(1 outside |l| 1), blended with the light's near cookie as `fog.wesl` `cloud_shadow` does; multiply the sun term by it. A host that does
so should set `shadow_far_direct` 0 to switch the fog pass's surface subtraction off. Not built here: the library has no material of its own.

## Surface term at full resolution (`clouds.shadow_far_full_res`)

The surface term above is a colour subtraction per half-resolution texel, from the scene colour at the texel's pixel. Two faults follow. At a ridge or a
cloud edge the texel's colour is not the colour of the full-resolution pixel it is spread onto, so the subtraction can take away more than the pixel holds:
black and red fringes. And on far ground seen at a grazing angle neighbouring texels are more than 5 % apart in depth, so the composite's same-surface
weights pick one texel and a shadow edge steps with the texel grid (4-8 px). With `shadow_far_full_res` true the march leaves the surface term out and the
composite (`fog.wesl` `far_full`) applies it per full-resolution pixel from that pixel's own depth, as a share of the pixel's own colour: the
premultiplied output is `rgb + share * a_ap * (1 - a)` with alpha `1 - (1 - a)(1 - share)`, which is `dst - share * (dst - a_ap)` over the fog
without reading the destination, so it cannot go negative. Clouds in front of the surface mask the share as in the march (the composite reads the cloud
front depth at binding 10). Default false = the subtraction above. Not carried: the march's scale by final / opaque (glass in front of the surface).

## Gate

G69 (tests/look.rs), `--mountains`, pose `mtn_west`, 16 h, coverage 0.4. Far band (terrain 15-60 km away, from a march against the
terrain): luma variance higher with the far cookie on than off by more than 3 x the spread over three `resolve.jitter_step` patterns;
near band (< 8 km) bit-identical; red arms: the far cookie drawn but unread (`shadow_far_direct=0`, `sky.cloud_shafts=false`; gain ~0) and `shadow_far_blend=0.5` (the fade reaches the near band).
Cost gate owed (docs/handover.md): one band (1/8 of 512^2) per frame of the shadow shader, half the near cookie's work per frame at the same
texel count (its cycle is 8 frames, the near one's 4); not measured (shared machine).

G72 (tests/look.rs), `--mountains`, pose `mtn_west`, 14 h, coverage 0.4, 1600x900, preset E mode 0 without `air_scale_far_m`: pure-black pixels, orange pixels and
pixels taken from more than 30 levels above the off arm to under 16 within 2 px of a depth discontinuity, each no more than the off arm's plus a floor from three
jitter patterns; and the surface darkening nearer a full-resolution march's than the half-resolution path's by more than that floor. Red arm: the half-resolution
path (`shadow_far_full_res` false).
