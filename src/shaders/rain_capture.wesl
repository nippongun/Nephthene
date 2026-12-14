// Depth capture -> height map (config rain.capture; src/rain/capture.rs). The capture camera looks straight down (-y) with an
// orthographic reverse-Z projection; each texel's height is the camera's world y plus the view-space z of its prepass depth. Depth 0
// (the far plane: no geometry) is no roof. Row 0 is the north (+z) edge like the roof grid; the camera's screen top is -z, so rows flip.
import bevy_render::view::View;

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var depth: texture_depth_2d;

const NO_ROOF: f32 = -1000000000.0;

@fragment
fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let n = textureDimensions(depth);
    let p = vec2<u32>(pos.xy);
    let d = textureLoad(depth, vec2<u32>(p.x, n.y - 1u - p.y), 0);
    if (d <= 0.0) { return vec4<f32>(NO_ROOF, 0.0, 0.0, 1.0); }
    let v = view.view_from_clip * vec4<f32>(0.0, 0.0, d, 1.0);
    return vec4<f32>(view.world_position.y + v.z / v.w, 0.0, 0.0, 1.0);
}
