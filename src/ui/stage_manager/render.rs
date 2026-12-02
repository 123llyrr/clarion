//! Offscreen card textures and the mesh render path for the Stage Manager
//! rail.

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::backend::renderer::element::utils::{
    Relocate, RelocateRenderElement, RescaleRenderElement,
};
use smithay::backend::renderer::element::{Element as _, Id, Kind};
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::utils::CommitCounter;
use clarion_config::CornerRadius;
use smithay::output::Output;
use smithay::utils::{Logical, Point, Rectangle, Scale, Size, Transform};

use crate::clarion_render_elements;
use crate::layout::scene_source::WindowLookup;
use crate::layout::{LayoutElement as _, LayoutElementRenderElement};
use crate::render_helpers::clipped_surface::ClippedSurfaceRenderElement;
use crate::render_helpers::mesh::{MeshRenderElement};
use crate::render_helpers::offscreen::{NativeOffscreenBuffer, OffscreenBuffer};
use crate::render_helpers::renderer::ClarionRenderer;
use crate::render_helpers::vulkan::VulkanTexture;
use crate::render_helpers::vulkan::native::NativeRenderer;
use crate::render_helpers::RenderCtx;
use crate::window::Mapped;

use super::mesh::card_mesh_area;
use super::{StageManagerUi, StageRailPlan};

clarion_render_elements! {
    StageRailRenderElement<R> => {
        Thumbnail = RelocateRenderElement<RescaleRenderElement<LayoutElementRenderElement<R>>>,
        ClippedThumbnail =
            RelocateRenderElement<RescaleRenderElement<ClippedSurfaceRenderElement<R>>>,
        Mesh = MeshRenderElement,
        Button = MemoryRenderBufferRenderElement<R>,
    }
}

clarion_render_elements! {
    StageCardElement<R> => {
        Element = RelocateRenderElement<RescaleRenderElement<LayoutElementRenderElement<R>>>,
        Clipped = RelocateRenderElement<RescaleRenderElement<ClippedSurfaceRenderElement<R>>>,
    }
}

/// Persistent offscreen card texture: the window content + rounded clip is
/// rendered once per frame, then sampled by the perspective mesh.
#[derive(Debug)]
pub(super) struct CardTexture {
    pub(super) core_id: u64,
    pub(super) id: Id,
    pub(super) commit: CommitCounter,
    pub(super) gles: OffscreenBuffer,
    pub(super) native: NativeOffscreenBuffer,
    /// Last rendered GLES sampling source, reused until the content or the
    /// card slot changes.
    pub(super) last_gles: Option<(GlesTexture, Size<f64, smithay::utils::Buffer>)>,
    /// Last rendered Vulkan sampling source.
    pub(super) last_native: Option<(VulkanTexture, Size<f64, smithay::utils::Buffer>)>,
    pub(super) rendered_at: Option<std::time::Instant>,
    pub(super) rendered_size: Option<Size<f64, Logical>>,
    pub(super) rendered_scale: Option<f64>,
}

impl StageManagerUi {
    /// Render the rail. `windows` resolves core identities to live windows.
    pub(crate) fn render_output<R: ClarionRenderer>(
        &self,
        plan: &StageRailPlan,
        output: &Output,
        windows: &dyn WindowLookup<Mapped>,
        mut ctx: RenderCtx<R>,
        push: &mut dyn FnMut(StageRailRenderElement<R>),
    ) {
        if plan.is_empty() {
            return;
        }
        let output_scale = output.current_scale().fractional_scale();

        // The close badge is upright in screen space and must sit above the
        // affine card mesh. Scene passes are front-to-back, so it is pushed
        // before the cards.
        self.render_close_buttons(plan, output_scale, &mut ctx, push);
        let mut meshed = false;
        if let Some(mut gles) = ctx.as_gles() {
            if MeshRenderElement::is_available(gles.renderer) {
                self.render_cards_gles(plan, output_scale, windows, &mut gles, push);
                meshed = true;
            }
        }
        if !meshed {
            if let Some(mut native) = ctx.as_native() {
                self.render_cards_native(plan, output_scale, windows, &mut native, push);
                meshed = true;
            }
        }
        // Renderers without mesh support fall back to a flat, clipped card.
        if !meshed {
            self.render_cards_flat(plan, output_scale, windows, &mut ctx, push);
        }
    }

    /// Draw the hovered card's close badge above the mesh. The glyph is
    /// pre-rasterised once per physical edge length.
    fn render_close_buttons<R: ClarionRenderer>(
        &self,
        plan: &StageRailPlan,
        output_scale: f64,
        ctx: &mut RenderCtx<'_, R>,
        push: &mut dyn FnMut(StageRailRenderElement<R>),
    ) {
        for card in &plan.cards {
            let Some(close) = card.close else {
                continue;
            };
            let alpha = plan.alpha * card.alpha * close.alpha;
            if alpha <= 0.01 {
                continue;
            }
            let size = self.tuning.close_button_size;
            let px = (size * output_scale).round().max(8.) as i32;
            let buffer = {
                let mut cache = self.close_buttons.borrow_mut();
                cache
                    .entry(px)
                    .or_insert_with(|| close_button_buffer(px))
                    .clone()
            };
            let location = close.rect.loc.to_physical_precise_round(output_scale);
            let src = Rectangle::from_size(Size::from((f64::from(px), f64::from(px))));
            let glyph_size = Size::from((size.round() as i32, size.round() as i32));
            match MemoryRenderBufferRenderElement::from_buffer(
                ctx.renderer,
                location,
                &buffer,
                Some(alpha),
                Some(src),
                Some(glyph_size),
                Kind::Unspecified,
            ) {
                Ok(element) => push(StageRailRenderElement::Button(element)),
                Err(error) => {
                    tracing::warn!("stage card close button import failed: {error:?}");
                }
            }
        }
    }

    fn render_cards_gles<R: ClarionRenderer>(
        &self,
        plan: &StageRailPlan,
        output_scale: f64,
        windows: &dyn WindowLookup<Mapped>,
        ctx: &mut RenderCtx<'_, GlesRenderer>,
        push: &mut dyn FnMut(StageRailRenderElement<R>),
    ) {
        for card in &plan.cards {
            let Some(mapped) = windows.window(card.core_id) else {
                continue;
            };
            let Some((area, vertices)) = card_mesh_area(card, self.tuning.shear) else {
                continue;
            };
            let slot = card.geometry.size;
            self.ensure_texture(card.core_id);
            let mut textures = self.textures.borrow_mut();
            let Some(texture) = textures
                .iter_mut()
                .find(|texture| texture.core_id == card.core_id)
            else {
                continue;
            };
            let stale = texture.last_gles.is_none()
                || texture.rendered_size != Some(slot)
                || texture.rendered_scale != Some(output_scale)
                || (plan.refresh_textures
                    && texture.rendered_at.is_none_or(|at| {
                        at.elapsed().as_millis() as u64 >= self.tuning.texture_interval_ms
                    }));
            if stale {
                let elements = collect_card_elements(
                    ctx,
                    mapped,
                    slot,
                    output_scale,
                    self.tuning.radius,
                );
                if elements.is_empty() {
                    continue;
                }
                let rendered = texture
                    .gles
                    .render(ctx.renderer, Scale::from(output_scale), &elements);
                let (rendered, _sync, _data) = match rendered {
                    Ok(rendered) => rendered,
                    Err(error) => {
                        tracing::warn!("stage card offscreen render failed: {error:?}");
                        continue;
                    }
                };
                texture.last_gles = Some((rendered.texture().clone(), rendered.src().size));
                texture.rendered_at = Some(std::time::Instant::now());
                texture.rendered_size = Some(slot);
                texture.rendered_scale = Some(output_scale);
                texture.commit.increment();
            }
            let Some((texture_id, src)) = &texture.last_gles else {
                continue;
            };
            push(StageRailRenderElement::Mesh(MeshRenderElement::new(
                texture.id.clone(),
                texture.commit,
                texture_id.clone(),
                *src,
                area,
                vertices,
                plan.alpha * card.alpha,
                Kind::Unspecified,
            )));
        }
    }

    fn render_cards_native<R: ClarionRenderer>(
        &self,
        plan: &StageRailPlan,
        output_scale: f64,
        windows: &dyn WindowLookup<Mapped>,
        ctx: &mut RenderCtx<'_, NativeRenderer>,
        push: &mut dyn FnMut(StageRailRenderElement<R>),
    ) {
        for card in &plan.cards {
            let Some(mapped) = windows.window(card.core_id) else {
                continue;
            };
            let Some((area, vertices)) = card_mesh_area(card, self.tuning.shear) else {
                continue;
            };
            let slot = card.geometry.size;
            self.ensure_texture(card.core_id);
            let mut textures = self.textures.borrow_mut();
            let Some(texture) = textures
                .iter_mut()
                .find(|texture| texture.core_id == card.core_id)
            else {
                continue;
            };
            let stale = texture.last_native.is_none()
                || texture.rendered_size != Some(slot)
                || texture.rendered_scale != Some(output_scale)
                || (plan.refresh_textures
                    && texture.rendered_at.is_none_or(|at| {
                        at.elapsed().as_millis() as u64 >= self.tuning.texture_interval_ms
                    }));
            if stale {
                let elements = collect_card_elements(
                    ctx,
                    mapped,
                    slot,
                    output_scale,
                    self.tuning.radius,
                );
                if elements.is_empty() {
                    continue;
                }
                let rendered = texture
                    .native
                    .render(ctx.renderer, Scale::from(output_scale), &elements);
                let (rendered, _sync, geometry, _states, _commit) = match rendered {
                    Ok(rendered) => rendered,
                    Err(error) => {
                        tracing::warn!("stage card native offscreen render failed: {error:?}");
                        continue;
                    }
                };
                let used =
                    Size::from((f64::from(geometry.size.w), f64::from(geometry.size.h)));
                texture.last_native = Some((rendered, used));
                texture.rendered_at = Some(std::time::Instant::now());
                texture.rendered_size = Some(slot);
                texture.rendered_scale = Some(output_scale);
                texture.commit.increment();
            }
            let Some((texture_id, used)) = &texture.last_native else {
                continue;
            };
            push(StageRailRenderElement::Mesh(
                MeshRenderElement::new_vulkan(
                    texture.id.clone(),
                    texture.commit,
                    texture_id.clone(),
                    *used,
                    area,
                    vertices,
                    plan.alpha * card.alpha,
                    Kind::Unspecified,
                ),
            ));
        }
    }

    fn render_cards_flat<R: ClarionRenderer>(
        &self,
        plan: &StageRailPlan,
        output_scale: f64,
        windows: &dyn WindowLookup<Mapped>,
        ctx: &mut RenderCtx<'_, R>,
        push: &mut dyn FnMut(StageRailRenderElement<R>),
    ) {
        let clip_shader = ClippedSurfaceRenderElement::clip_program(ctx.renderer);
        for card in &plan.cards {
            let Some(mapped) = windows.window(card.core_id) else {
                continue;
            };
            let size = mapped.size().to_f64();
            if size.w < 1. || size.h < 1. {
                continue;
            }
            let geo = card.geometry;
            if geo.size.w < 1. || geo.size.h < 1. {
                continue;
            }
            // Without a mesh, fit the window into the slot and apply a flat
            // horizontal approximation of the rotation.
            let flat = card.angle.cos().abs().clamp(0.02, 1.);
            let fit = (geo.size.w / size.w).min(geo.size.h / size.h).max(0.01);
            let thumb = Scale::from(fit * flat);
            let content: Size<f64, Logical> = Size::from((size.w * thumb.x, size.h * thumb.y));
            let offset = Point::from((
                (geo.size.w - content.w) / 2.,
                (geo.size.h - content.h) / 2.,
            ));
            let window_geo = Rectangle::from_size(size);
            let radius = CornerRadius::from((self.tuning.radius / thumb.y.max(f64::EPSILON)) as f32);
            let location = (geo.loc + offset).to_physical_precise_round(output_scale);
            mapped.render_normal(
                ctx.r(),
                Point::from((0., 0.)),
                Scale::from(output_scale),
                plan.alpha * card.alpha,
                &mut |elem| match elem {
                    LayoutElementRenderElement::Wayland(elem) => {
                        let clip = clip_shader.clone().filter(|_| {
                            ClippedSurfaceRenderElement::will_clip(
                                &elem,
                                Scale::from(output_scale),
                                window_geo,
                                radius,
                            )
                        });
                        match clip {
                            Some(shader) => {
                                let elem = ClippedSurfaceRenderElement::new(
                                    elem,
                                    Scale::from(output_scale),
                                    window_geo,
                                    shader,
                                    radius,
                                );
                                let elem = RescaleRenderElement::from_element(
                                    elem,
                                    Point::<i32, smithay::utils::Physical>::from((0, 0)),
                                    thumb,
                                );
                                push(StageRailRenderElement::ClippedThumbnail(
                                    RelocateRenderElement::from_element(
                                        elem,
                                        location,
                                        Relocate::Relative,
                                    ),
                                ));
                            }
                            None => {
                                let elem = RescaleRenderElement::from_element(
                                    LayoutElementRenderElement::Wayland(elem),
                                    Point::<i32, smithay::utils::Physical>::from((0, 0)),
                                    thumb,
                                );
                                push(StageRailRenderElement::Thumbnail(
                                    RelocateRenderElement::from_element(
                                        elem,
                                        location,
                                        Relocate::Relative,
                                    ),
                                ));
                            }
                        }
                    }
                    other => {
                        let elem = RescaleRenderElement::from_element(
                            other,
                            Point::<i32, smithay::utils::Physical>::from((0, 0)),
                            thumb,
                        );
                        push(StageRailRenderElement::Thumbnail(
                            RelocateRenderElement::from_element(
                                elem,
                                location,
                                Relocate::Relative,
                            ),
                        ));
                    }
                },
            );
        }
    }

    fn ensure_texture(&self, core_id: u64) {
        let mut textures = self.textures.borrow_mut();
        if !textures.iter().any(|texture| texture.core_id == core_id) {
            textures.push(CardTexture {
                core_id,
                id: Id::new(),
                commit: CommitCounter::default(),
                gles: OffscreenBuffer::default(),
                native: NativeOffscreenBuffer::default(),
                last_gles: None,
                last_native: None,
                rendered_at: None,
                rendered_size: None,
                rendered_scale: None,
            });
        }
    }

}

/// Collect the card content scaled to the card size, clipped to rounded
/// corners, for an offscreen render.
fn collect_card_elements<R: ClarionRenderer>(
    ctx: &mut RenderCtx<'_, R>,
    mapped: &Mapped,
    slot: Size<f64, Logical>,
    output_scale: f64,
    corner_radius: f64,
) -> Vec<StageCardElement<R>> {
    let size = mapped.size().to_f64();
    if size.w < 1. || size.h < 1. || slot.w < 1. || slot.h < 1. {
        return Vec::new();
    }
    // The card is the window at a common scale, so the content fills it.
    let fit = (slot.w / size.w).min(slot.h / size.h).max(0.01);
    let thumb = Scale::from(fit);
    let content: Size<f64, Logical> = Size::from((size.w * fit, size.h * fit));
    let offset = Point::from((
        ((slot.w - content.w) / 2.).round() as i32,
        ((slot.h - content.h) / 2.).round() as i32,
    ));
    let window_geo = Rectangle::from_size(size);
    let radius = CornerRadius::from((corner_radius / fit.max(f64::EPSILON)) as f32);
    let clip_shader = ClippedSurfaceRenderElement::clip_program(ctx.renderer);
    let mut elements = Vec::new();
    mapped.render_normal(
        ctx.r(),
        Point::from((0., 0.)),
        Scale::from(output_scale),
        1.,
        &mut |elem| match elem {
            LayoutElementRenderElement::Wayland(elem) => {
                let clip = clip_shader.clone().filter(|_| {
                    ClippedSurfaceRenderElement::will_clip(
                        &elem,
                        Scale::from(output_scale),
                        window_geo,
                        radius,
                    )
                });
                match clip {
                    Some(shader) => {
                        let elem = ClippedSurfaceRenderElement::new(
                            elem,
                            Scale::from(output_scale),
                            window_geo,
                            shader,
                            radius,
                        );
                        let elem = RescaleRenderElement::from_element(
                            elem,
                            Point::<i32, smithay::utils::Physical>::from((0, 0)),
                            thumb,
                        );
                        elements.push(StageCardElement::Clipped(
                            RelocateRenderElement::from_element(
                                elem,
                                offset,
                                Relocate::Relative,
                            ),
                        ));
                    }
                    None => {
                        let elem = RescaleRenderElement::from_element(
                            LayoutElementRenderElement::Wayland(elem),
                            Point::<i32, smithay::utils::Physical>::from((0, 0)),
                            thumb,
                        );
                        elements.push(StageCardElement::Element(
                            RelocateRenderElement::from_element(
                                elem,
                                offset,
                                Relocate::Relative,
                            ),
                        ));
                    }
                }
            }
            other => {
                let elem = RescaleRenderElement::from_element(
                    other,
                    Point::<i32, smithay::utils::Physical>::from((0, 0)),
                    thumb,
                );
                elements.push(StageCardElement::Element(
                    RelocateRenderElement::from_element(elem, offset, Relocate::Relative),
                ));
            }
        },
    );
    elements
}


/// Rasterise the close badge: a translucent dark disc with a white cross.
///
/// The bytes are premultiplied BGRA, matching `Fourcc::Argb8888` in memory.
pub(super) fn close_button_image(px: i32) -> Vec<u8> {
    let px = px.max(8);
    let size = px as f64;
    let centre = size / 2.;
    let radius = centre - 0.75;
    let arm = radius * 0.44;
    let half_stroke = (size * 0.05).max(0.9);
    let diagonal = std::f64::consts::FRAC_1_SQRT_2;
    let (x0, y0) = (centre - arm * diagonal, centre - arm * diagonal);
    let (x1, y1) = (centre + arm * diagonal, centre + arm * diagonal);
    let (x2, y2) = (centre + arm * diagonal, centre - arm * diagonal);
    let (x3, y3) = (centre - arm * diagonal, centre + arm * diagonal);
    let disc = (0.10_f64, 0.10, 0.12);
    let disc_alpha = 0.5;
    let cross = (1.0_f64, 1.0, 1.0);
    let cross_alpha = 0.95;

    let mut pixels = Vec::with_capacity((px * px * 4) as usize);
    for y in 0..px {
        for x in 0..px {
            let sx = f64::from(x) + 0.5;
            let sy = f64::from(y) + 0.5;
            let dist = ((sx - centre).powi(2) + (sy - centre).powi(2)).sqrt();
            let a_disc = (radius - dist + 0.5).clamp(0., 1.) * disc_alpha;
            let a_cross = (half_stroke + 0.5
                - segment_distance(sx, sy, x0, y0, x1, y1)
                    .min(segment_distance(sx, sy, x2, y2, x3, y3)))
            .clamp(0., 1.)
                * cross_alpha;
            // Source-over: the cross sits on top of the disc.
            let a = a_cross + a_disc * (1. - a_cross);
            let channel = |base: f64, over: f64| {
                (((over * a_cross + base * a_disc * (1. - a_cross)) * 255.).round()
                    .clamp(0., 255.)) as u8
            };
            let b = channel(disc.2, cross.2);
            let g = channel(disc.1, cross.1);
            let r = channel(disc.0, cross.0);
            pixels.extend_from_slice(&[b, g, r, (a * 255.).round().clamp(0., 255.) as u8]);
        }
    }
    pixels
}

fn close_button_buffer(px: i32) -> MemoryRenderBuffer {
    MemoryRenderBuffer::from_slice(
        &close_button_image(px),
        Fourcc::Argb8888,
        (px, px),
        1,
        Transform::Normal,
        None,
    )
}

/// Distance from `(px, py)` to the segment `(ax, ay)..(bx, by)`.
fn segment_distance(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let length_sq = dx * dx + dy * dy;
    let t = if length_sq <= f64::EPSILON {
        0.
    } else {
        (((px - ax) * dx + (py - ay) * dy) / length_sq).clamp(0., 1.)
    };
    let (cx, cy) = (ax + dx * t, ay + dy * t);
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}
