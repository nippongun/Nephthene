//! Depth capture (config `rain.capture`): an orthographic camera above the view camera looks straight down every `capture_every`
//! frames. Render world: after its prepass, `convert` turns the prepass depth into world height (shaders/rain_capture.wesl) in the
//! capture's R32Float image, which the rain material binds (rain.wesl `capture`). Between captures the image keeps the last heights.
use bevy::{
    core_pipeline::{FullscreenShader, prepass::ViewPrepassTextures, schedule::Core3d, Core3dSystems},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_asset::RenderAssets,
        render_resource::{binding_types::{texture_depth_2d, uniform_buffer}, *},
        renderer::{RenderContext, ViewQuery},
        texture::GpuImage,
        view::{ViewUniform, ViewUniformOffset, ViewUniforms},
    },
    shader::Shader,
};

const SHADER: &str = "embedded://nephthene/shaders/rain_capture.wesl";

/// The capture camera (`rain.capture`): `height` is its height image (R32Float, `px` square texels over `span` m). Public so a host whose
/// systems query `Camera3d` can exclude it (`Without<RainCapture>`).
#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct RainCapture { pub height: Handle<Image>, pub px: u32, pub span: f32 }

pub(crate) fn plugin(app: &mut App) {
    app.add_plugins(ExtractComponentPlugin::<RainCapture>::default());
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app.add_systems(RenderStartup, init)
        .add_systems(Core3d, convert.after(Core3dSystems::Prepass).before(Core3dSystems::MainPass));
}

#[derive(Resource)]
struct CaptureRender { layout: BindGroupLayoutDescriptor, pipeline: CachedRenderPipelineId }

fn init(mut commands: Commands, assets: Res<AssetServer>, fullscreen: Res<FullscreenShader>, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new("rain_capture", &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (uniform_buffer::<ViewUniform>(true), texture_depth_2d())));
    let shader: Handle<Shader> = assets.load(SHADER);
    let pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("rain_capture".into()), layout: vec![layout.clone()], vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState { shader, entry_point: Some("fragment".into()), targets: vec![Some(TextureFormat::R32Float.into())], ..default() }),
        ..default()
    });
    commands.insert_resource(CaptureRender { layout, pipeline });
}

/// The capture view's prepass depth -> world height in its height image (no geometry = NO_ROOF).
fn convert(view: ViewQuery<(&RainCapture, &ViewPrepassTextures, &ViewUniformOffset)>, render: Option<Res<CaptureRender>>, cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>, view_uniforms: Res<ViewUniforms>, mut ctx: RenderContext) {
    let Some(render) = render else { return };
    let (cap, prepass, offset) = view.into_inner();
    let (Some(pipeline), Some(out), Some(depth), Some(v)) = (cache.get_render_pipeline(render.pipeline), images.get(&cap.height), prepass.depth_only_view(), view_uniforms.uniforms.binding()) else { return };
    let bg = ctx.render_device().create_bind_group("rain_capture", &cache.get_bind_group_layout(&render.layout), &BindGroupEntries::sequential((v, depth)));
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("rain_capture"),
        color_attachments: &[Some(RenderPassColorAttachment { view: &out.texture_view, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Load, store: StoreOp::Store } })],
        depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bg, &[offset.offset]);
    pass.draw(0..3, 0..1);
}
