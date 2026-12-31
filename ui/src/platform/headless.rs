//! Deterministic headless backend (`HeadlessBackend` & `HeadlessRunner`) for `cargo test`.
//!
//! Executes the exact same event, layout, scroll, hit-test, image-cache, and display-list
//! pipeline as the native OS backends without needing a display server or GPU.

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use crate::color::Color;
use crate::geometry::Size;
use crate::layout::{FallbackTextMeasurer, HitTester, ScrollRegistry, TextMeasurer};
use crate::platform::{
    AppContext, Application, Backend, BackendError, PlatformEvent, WakeupHandle, WindowCommand,
};
use crate::scene::{DisplayList, ImageCache, ImageData, ImageId, SceneBuilder};

/// Headless implementation of [`Backend`] recording rendered frames, image syncs, and commands.
pub struct HeadlessBackend {
    viewport: Size,
    scale_factor: f32,
    maximized: bool,
    measurer: FallbackTextMeasurer,
    uploaded_images: HashSet<ImageId>,
    evicted_images: Vec<ImageId>,
    last_scene: Option<DisplayList>,
    render_count: usize,
    commands: Vec<WindowCommand>,
    clipboard: Option<String>,
}

impl HeadlessBackend {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            viewport: Size::new(width, height),
            scale_factor: 1.0,
            maximized: false,
            measurer: FallbackTextMeasurer,
            uploaded_images: HashSet::new(),
            evicted_images: Vec::new(),
            last_scene: None,
            render_count: 0,
            commands: Vec::new(),
            clipboard: None,
        }
    }

    pub fn set_scale_factor(&mut self, scale: f32) {
        self.scale_factor = scale.max(0.5);
    }

    pub fn set_clipboard(&mut self, text: Option<String>) {
        self.clipboard = text;
    }

    pub fn last_scene(&self) -> Option<&DisplayList> {
        self.last_scene.as_ref()
    }

    pub fn render_count(&self) -> usize {
        self.render_count
    }

    pub fn uploaded_images(&self) -> &HashSet<ImageId> {
        &self.uploaded_images
    }

    pub fn evicted_images(&self) -> &[ImageId] {
        &self.evicted_images
    }

    pub fn commands(&self) -> &[WindowCommand] {
        &self.commands
    }

    pub fn clear_commands(&mut self) {
        self.commands.clear();
    }
}

impl Backend for HeadlessBackend {
    fn text_measurer(&self) -> &dyn TextMeasurer {
        &self.measurer
    }

    fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    fn viewport_size(&self) -> Size {
        self.viewport
    }

    fn is_maximized(&self) -> bool {
        self.maximized
    }

    fn upload_image(&mut self, id: ImageId, _data: &ImageData) {
        self.uploaded_images.insert(id);
    }

    fn evict_image(&mut self, id: ImageId) {
        self.uploaded_images.remove(&id);
        self.evicted_images.push(id);
    }

    fn render(&mut self, scene: &DisplayList) -> Result<(), BackendError> {
        self.last_scene = Some(scene.clone());
        self.render_count += 1;
        Ok(())
    }

    fn apply_command(&mut self, cmd: WindowCommand) {
        if matches!(cmd, WindowCommand::ToggleMaximize) {
            self.maximized = !self.maximized;
        }
        self.commands.push(cmd);
    }

    fn read_clipboard_text(&self) -> Option<String> {
        self.clipboard.clone()
    }
}

/// Drives an [`Application`] against [`HeadlessBackend`] for end-to-end deterministic tests.
pub struct HeadlessRunner<A: Application> {
    pub app: A,
    pub backend: HeadlessBackend,
    pub hits: HitTester,
    pub scrolls: ScrollRegistry,
    pub images: ImageCache,
    wake_count: Arc<AtomicUsize>,
    wakeup: WakeupHandle,
    needs_animation: bool,
}

impl<A: Application> HeadlessRunner<A> {
    pub fn new(mut app: A, width: f32, height: f32) -> Self {
        let wake_count = Arc::new(AtomicUsize::new(0));
        let wc = Arc::clone(&wake_count);
        let wakeup = WakeupHandle::new(move || {
            wc.fetch_add(1, Ordering::Relaxed);
        });
        app.on_init(wakeup.clone());
        let mut runner = Self {
            app,
            backend: HeadlessBackend::new(width, height),
            hits: HitTester::default(),
            scrolls: ScrollRegistry::default(),
            images: ImageCache::new(10 * 1024 * 1024, 128),
            wake_count,
            wakeup,
            needs_animation: false,
        };
        runner.render_frame();
        runner
    }

    pub fn wake_count(&self) -> usize {
        self.wake_count.load(Ordering::Relaxed)
    }

    pub fn needs_animation(&self) -> bool {
        self.needs_animation
    }

    /// Dispatches one event and re-renders if the application requests a redraw.
    pub fn dispatch(&mut self, event: PlatformEvent) -> bool {
        if let PlatformEvent::Resized {
            size,
            scale_factor,
            maximized,
        } = &event
        {
            self.backend.viewport = *size;
            self.backend.scale_factor = *scale_factor;
            self.backend.maximized = *maximized;
        }
        let mut cmds = Vec::new();
        let clipboard = self.backend.read_clipboard_text();
        let redraw = {
            let mut ctx = AppContext {
                viewport: self.backend.viewport_size(),
                scale_factor: self.backend.scale_factor(),
                maximized: self.backend.is_maximized(),
                hits: &mut self.hits,
                scrolls: &mut self.scrolls,
                images: &mut self.images,
                text_measurer: self.backend.text_measurer(),
                clipboard_text: clipboard,
                commands: &mut cmds,
                wakeup: self.wakeup.clone(),
            };
            self.app.on_event(event, &mut ctx)
        };
        let mut force_redraw = redraw;
        for cmd in cmds {
            if matches!(
                cmd,
                WindowCommand::RequestRedraw | WindowCommand::RequestRedrawRect(_)
            ) {
                force_redraw = true;
            }
            self.backend.apply_command(cmd);
        }
        if force_redraw {
            self.render_frame();
        } else {
            self.needs_animation = self.app.wants_animation() || self.scrolls.has_active_inertia();
        }
        force_redraw
    }

    /// Renders one frame, synchronizing [`ImageCache`] uploads/evictions with [`HeadlessBackend`].
    pub fn render_frame(&mut self) {
        let partial = self.app.dirty_rect_hint().filter(|r| !r.is_empty());
        if partial.is_none() {
            self.hits.clear();
        }
        let mut cmds = Vec::new();
        let mut builder = SceneBuilder::new(Color::from_hex(0x161210));
        if let Some(dirty) = partial {
            builder.set_dirty_rect(dirty);
        }
        {
            let mut ctx = AppContext {
                viewport: self.backend.viewport_size(),
                scale_factor: self.backend.scale_factor(),
                maximized: self.backend.is_maximized(),
                hits: &mut self.hits,
                scrolls: &mut self.scrolls,
                images: &mut self.images,
                text_measurer: self.backend.text_measurer(),
                clipboard_text: None,
                commands: &mut cmds,
                wakeup: self.wakeup.clone(),
            };
            self.app.render(&mut ctx, &mut builder);
        }
        let (evictions, uploads) = self.images.drain_sync();
        for id in evictions {
            self.backend.evict_image(id);
        }
        for (id, data) in uploads {
            self.backend.upload_image(id, &data);
        }
        let list = builder.finish();
        self.needs_animation = list.needs_animation || self.app.wants_animation();
        let _ = self.backend.render(&list);
        for cmd in cmds {
            self.backend.apply_command(cmd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Corners, Point, Rect};
    use crate::layout::{HitKind, PointerCursor, WidgetId};
    use crate::platform::MouseButton;

    struct CounterApp {
        clicks: usize,
        animating: bool,
    }

    impl Application for CounterApp {
        fn on_event(&mut self, event: PlatformEvent, ctx: &mut AppContext<'_>) -> bool {
            match event {
                PlatformEvent::PointerDown {
                    pos,
                    button: MouseButton::Left,
                    ..
                } => {
                    if let Some(hit) = ctx.hits.hit_test(pos) {
                        if hit.id == WidgetId::from_label("cta") {
                            self.clicks += 1;
                            self.animating = self.clicks % 2 == 1;
                            return true;
                        }
                    }
                    false
                }
                PlatformEvent::AnimationFrame { .. } => self.animating,
                _ => false,
            }
        }

        fn render(&mut self, ctx: &mut AppContext<'_>, scene: &mut SceneBuilder) {
            let rect = Rect::new(20.0, 20.0, 120.0, 40.0);
            ctx.hits.register(
                WidgetId::from_label("cta"),
                rect,
                HitKind::Interactive,
                PointerCursor::Pointer,
            );
            scene.rounded_rect(rect, Corners::FULL, Some(Color::from_hex(0xF2B880).into()), None);
            if self.animating {
                scene.request_animation();
            }
        }
    }

    #[test]
    fn headless_runner_drives_hit_testing_animation_demand_and_idle_behavior() {
        let mut runner = HeadlessRunner::new(
            CounterApp {
                clicks: 0,
                animating: false,
            },
            400.0,
            300.0,
        );
        assert_eq!(runner.backend.render_count(), 1);
        assert!(!runner.needs_animation());

        // Clicking outside does not trigger unnecessary redraw.
        let redrawn = runner.dispatch(PlatformEvent::PointerDown {
            pos: Point::new(350.0, 250.0),
            button: MouseButton::Left,
            click_count: 1,
        });
        assert!(!redrawn);
        assert_eq!(runner.backend.render_count(), 1);

        // Clicking inside triggers state change, redraw, and on-demand animation.
        let redrawn = runner.dispatch(PlatformEvent::PointerDown {
            pos: Point::new(60.0, 35.0),
            button: MouseButton::Left,
            click_count: 1,
        });
        assert!(redrawn);
        assert_eq!(runner.app.clicks, 1);
        assert!(runner.needs_animation());

        // Clicking again returns to 0% idle.
        runner.dispatch(PlatformEvent::PointerDown {
            pos: Point::new(60.0, 35.0),
            button: MouseButton::Left,
            click_count: 1,
        });
        assert!(!runner.needs_animation());
    }
}
