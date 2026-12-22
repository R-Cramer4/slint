// Copyright © SixtyFPS GmbH <info@slint.dev>
// SPDX-License-Identifier: GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-4.0

//! How `PartialRenderer` decides which items to draw, with a renderer that records the calls.

use i_slint_core::graphics::Image;
use i_slint_core::item_rendering::{
    CachedRenderingData, ItemRenderer, ItemRendererFeatures, RenderBorderRectangle, RenderImage,
    RenderRectangle, RenderText, render_component_items,
};
use i_slint_core::items::{BoxShadow, ItemRc, Path, TextInput};
use i_slint_core::lengths::{
    ItemTransform, LogicalBorderRadius, LogicalPoint, LogicalRect, LogicalSize, LogicalVector,
    ScaleFactor,
};
use i_slint_core::partial_renderer::PartialRenderingState;
use i_slint_core::window::WindowInner;
use slint::{Color, ComponentHandle};
use std::cell::Cell;
use std::pin::Pin;

const SIZE: f32 = 300.;

struct RecordingRenderer<'a> {
    window: &'a WindowInner,
    /// The offset and the clip, both relative to the window.
    state: (LogicalVector, LogicalRect),
    saved: Vec<(LogicalVector, LogicalRect)>,
    drawn: Vec<(f32, f32)>,
    clip_queries: Cell<usize>,
}

impl RecordingRenderer<'_> {
    fn record(&mut self) {
        self.drawn.push((self.state.0.x, self.state.0.y));
    }
}

impl ItemRendererFeatures for RecordingRenderer<'_> {
    const SUPPORTS_TRANSFORMATIONS: bool = false;
}

#[rustfmt::skip]
impl ItemRenderer for RecordingRenderer<'_> {
    fn draw_rectangle(&mut self, rect: Pin<&dyn RenderRectangle>, _: &ItemRc, _: LogicalSize, _: &CachedRenderingData) {
        // Registers the dependency that makes the item dirty.
        rect.background();
        self.record();
    }
    fn draw_border_rectangle(&mut self, _: Pin<&dyn RenderBorderRectangle>, _: &ItemRc, _: LogicalSize, _: &CachedRenderingData) { self.record(); }
    fn draw_window_background(&mut self, _: Pin<&dyn RenderRectangle>, _: &ItemRc, _: LogicalSize, _: &CachedRenderingData) { self.record(); }
    fn draw_image(&mut self, _: Pin<&dyn RenderImage>, _: &ItemRc, _: LogicalSize, _: &CachedRenderingData) { unreachable!() }
    fn draw_text(&mut self, _: Pin<&dyn RenderText>, _: &ItemRc, _: LogicalSize, _: &CachedRenderingData) { unreachable!() }
    fn draw_text_input(&mut self, _: Pin<&TextInput>, _: &ItemRc, _: LogicalSize) { unreachable!() }
    fn draw_path(&mut self, _: Pin<&Path>, _: &ItemRc, _: LogicalSize) { unreachable!() }
    fn draw_box_shadow(&mut self, _: Pin<&BoxShadow>, _: &ItemRc, _: LogicalSize) { unreachable!() }
    fn draw_cached_pixmap(&mut self, _: &ItemRc, _: &dyn Fn(&mut dyn FnMut(u32, u32, &[u8]))) { unreachable!() }
    fn draw_string(&mut self, _: &str, _: Color) { unreachable!() }
    fn draw_image_direct(&mut self, _: Image) { unreachable!() }
    fn rotate(&mut self, _: f32) { unreachable!() }
    fn scale(&mut self, _: f32, _: f32) { unreachable!() }
    fn apply_opacity(&mut self, _: f32) { unreachable!() }

    fn combine_clip(&mut self, rect: LogicalRect, _: LogicalBorderRadius) -> bool {
        self.state.1 = self.state.1.intersection(&rect.translate(self.state.0)).unwrap_or_default();
        !self.state.1.is_empty()
    }
    fn get_current_clip(&self) -> LogicalRect {
        self.clip_queries.set(self.clip_queries.get() + 1);
        self.state.1.translate(-self.state.0)
    }
    fn translate(&mut self, distance: LogicalVector) { self.state.0 += distance; }
    fn current_transform(&self) -> ItemTransform {
        ItemTransform::translation(self.state.0.x, self.state.0.y)
    }
    fn save_state(&mut self) { self.saved.push(self.state); }
    fn restore_state(&mut self) { self.state = self.saved.pop().unwrap(); }
    fn scale_factor(&self) -> ScaleFactor { ScaleFactor::new(1.) }
    fn window(&self) -> &WindowInner { self.window }
    fn as_any(&mut self) -> Option<&mut dyn std::any::Any> { None }
}

/// Draws a frame, and returns the positions of the drawn items and how often the clip was read.
fn draw(window: &WindowInner, state: &PartialRenderingState) -> (Vec<(f32, f32)>, usize) {
    let size = LogicalSize::new(SIZE, SIZE);
    let mut renderer = state.create_partial_renderer(RecordingRenderer {
        window,
        state: (LogicalVector::default(), LogicalRect::new(LogicalPoint::default(), size)),
        saved: Vec::new(),
        drawn: Vec::new(),
        clip_queries: Cell::new(0),
    });
    window.draw_contents(|components, _| {
        state.apply_dirty_region(&mut renderer, components, size, None);
        for (component, origin) in components {
            let component = component.upgrade().unwrap();
            let adapter = renderer.window_adapter.clone();
            render_component_items(&component, &mut renderer, *origin, &adapter);
        }
    });
    let renderer = renderer.into_inner();
    (renderer.drawn, renderer.clip_queries.get())
}

slint::slint! {
    #[edition = "1.20"]
    export component TestCase inherits Window {
        in property <color> c: red;
        in property <length> clip-pos: 150px;
        width: 300px;
        height: 300px;
        changing := Rectangle { x: 10px; y: 10px; width: 20px; height: 20px; background: root.c; }
        skipped := Rectangle {
            x: 200px; y: 10px; width: 50px; height: 50px; background: gray;
            Rectangle { x: 5px; y: 5px; width: 10px; height: 10px; background: blue; }
        }
        overflowing := Rectangle {
            x: 200px; y: 100px; width: 50px; height: 50px; background: gray;
            Rectangle { x: -190px; y: -90px; width: 10px; height: 10px; background: blue; }
        }
        clipping := Rectangle {
            x: root.clip-pos; y: 200px; width: 50px; height: 50px; clip: true;
            Rectangle { x: -190px; y: -190px; width: 10px; height: 10px; background: blue; }
        }
    }
}

/// Deciding whether an item is drawn is costly without an FPU, so it must happen only once
/// for each item, whether the item is drawn, skipped, or only visited for its children.
#[test]
fn each_item_is_checked_once() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = TestCase::new().unwrap();
    let window = WindowInner::from_pub(ui.window());
    let state = PartialRenderingState::default();
    draw(window, &state);
    // A clip that moved isn't skipped as a whole anymore.
    ui.set_clip_pos(200.);
    draw(window, &state);

    ui.set_c(Color::from_rgb_u8(0, 0, 255));
    let (drawn, checks) = draw(window, &state);
    // The window, `changing`, and the child of `overflowing`.
    assert_eq!(drawn, [(0., 0.), (10., 10.), (10., 10.)]);
    // These three, `skipped`, `overflowing`, `clipping` and its child.
    assert_eq!(checks, 7);
}
