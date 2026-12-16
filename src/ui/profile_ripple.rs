use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::cairo;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::DrawingArea;

const RIPPLE_DURATION: Duration = Duration::from_millis(260);

#[derive(Clone, Copy)]
struct RippleState {
    origin_x: f64,
    origin_y: f64,
    rgb: (u8, u8, u8),
    is_dark: bool,
    strength_scale: f64,
    started_at: Instant,
}

#[derive(Clone)]
pub struct ProfileRippleOverlay {
    area: DrawingArea,
    state: Rc<RefCell<Option<RippleState>>>,
    tick_id: Rc<RefCell<Option<gtk4::TickCallbackId>>>,
}

impl Default for ProfileRippleOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl ProfileRippleOverlay {
    pub fn new() -> Self {
        let area = DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_can_target(false);
        area.set_focusable(false);
        area.set_visible(false);

        let state: Rc<RefCell<Option<RippleState>>> = Rc::new(RefCell::new(None));
        {
            let state = state.clone();
            area.set_draw_func(move |_area, cr, width, height| {
                let Some(st) = *state.borrow() else {
                    return;
                };
                let elapsed = st.started_at.elapsed().as_secs_f64();
                let t = (elapsed / RIPPLE_DURATION.as_secs_f64()).clamp(0.0, 1.0);
                if t >= 1.0 {
                    return;
                }
                let ease = 1.0 - (1.0 - t).powi(3);
                let fade = 1.0 - t;
                let w = f64::from(width.max(1));
                let h = f64::from(height.max(1));
                let ox = st.origin_x.clamp(0.0, w);
                let oy = st.origin_y.clamp(0.0, h);
                let dx = ox.max(w - ox);
                let dy = oy.max(h - oy);
                let max_radius = (dx * dx + dy * dy).sqrt().max(1.0);
                let radius = max_radius * ease;
                let inner_radius = (radius - 160.0).max(0.0);

                let r = f64::from(st.rgb.0) / 255.0;
                let g = f64::from(st.rgb.1) / 255.0;
                let b = f64::from(st.rgb.2) / 255.0;
                let scale = st.strength_scale.clamp(0.45, 1.35);
                let crest_alpha = (if st.is_dark { 0.30 } else { 0.24 }) * scale * fade;
                let fill_alpha = (if st.is_dark { 0.11 } else { 0.08 }) * scale * fade;

                let grad =
                    cairo::RadialGradient::new(ox, oy, inner_radius, ox, oy, radius.max(1.0));
                grad.add_color_stop_rgba(0.0, r, g, b, fill_alpha);
                grad.add_color_stop_rgba(0.76, r, g, b, crest_alpha);
                grad.add_color_stop_rgba(1.0, r, g, b, 0.0);
                let _ = cr.set_source(&grad);
                let _ = cr.paint();
            });
        }

        Self {
            area,
            state,
            tick_id: Rc::new(RefCell::new(None)),
        }
    }

    pub fn widget(&self) -> &DrawingArea {
        &self.area
    }

    pub fn trigger(
        &self,
        origin_x: f64,
        origin_y: f64,
        rgb: (u8, u8, u8),
        is_dark: bool,
        strength_scale: f64,
    ) {
        if let Some(prev) = self.tick_id.borrow_mut().take() {
            prev.remove();
        }
        *self.state.borrow_mut() = Some(RippleState {
            origin_x,
            origin_y,
            rgb,
            is_dark,
            strength_scale,
            started_at: Instant::now(),
        });
        self.area.set_visible(true);
        self.area.queue_draw();

        let state = self.state.clone();
        let tick_slot = self.tick_id.clone();
        let id = self.area.add_tick_callback(move |area, _clock| {
            let done = state
                .borrow()
                .is_none_or(|st| st.started_at.elapsed() >= RIPPLE_DURATION);
            if done {
                *state.borrow_mut() = None;
                *tick_slot.borrow_mut() = None;
                area.set_visible(false);
                area.queue_draw();
                return glib::ControlFlow::Break;
            }
            area.queue_draw();
            glib::ControlFlow::Continue
        });
        *self.tick_id.borrow_mut() = Some(id);
    }
}
