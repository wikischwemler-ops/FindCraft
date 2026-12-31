//! Motion of the Flow look: a mark glides to its new place, a new page fades in, and all of
//! it starts fast and ends softly. In every other look, and when animations are off in
//! Windows, everything is at its place at once. Nothing here decides where something ends up.

use eframe::egui::{Context, Id};

/// Seconds a mark or a page is on its way.
const TIME: f64 = 0.25;

/// Way from 0 to 1: fast at first, then slower and slower.
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(5)
}

/// Flow is chosen and Windows shows animations.
pub fn on() -> bool {
    crate::palette::is_flow() && allowed()
}

fn allowed() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let mut on = 1i32;
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, std::ptr::from_mut(&mut on).cast(), 0) };
        on != 0
    })
}

#[derive(Clone, Copy)]
struct Way {
    from: f32,
    to: f32,
    start: f64,
}

impl Way {
    fn at(self, now: f64) -> f32 {
        self.from + (self.to - self.from) * ease(((now - self.start) / TIME) as f32)
    }
}

/// Where a mark is on its way to `to`. The first time, and when it is further away than
/// `reach`, it is there at once.
pub fn glide(ctx: &Context, id: Id, to: f32, reach: f32) -> f32 {
    glide_if(ctx, id, to, reach, on())
}

fn glide_if(ctx: &Context, id: Id, to: f32, reach: f32, on: bool) -> f32 {
    let now = ctx.input(|i| i.time);
    let there = Way {
        from: to,
        to,
        start: now - TIME,
    };
    let mut way = ctx
        .data(|d| d.get_temp::<Way>(id))
        .filter(|w| on && (w.to - to).abs() <= reach)
        .unwrap_or(there);
    if way.to != to {
        way = Way {
            from: way.at(now),
            to,
            start: now,
        };
    }
    ctx.data_mut(|d| d.insert_temp(id, way));
    if now - way.start < TIME {
        ctx.request_repaint();
        way.at(now)
    } else {
        to
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::RawInput;

    /// One frame at this time.
    fn frame<R>(ctx: &Context, time: f64, mut f: impl FnMut(&Context) -> R) -> R {
        let mut out = None;
        let input = RawInput {
            time: Some(time),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| out = Some(f(ctx)));
        out.expect("the frame ran")
    }

    #[test]
    fn a_mark_starts_where_it_is_and_ends_where_it_belongs() {
        let ctx = Context::default();
        let at = |time: f64, to: f32| {
            frame(&ctx, time, |ctx| glide_if(ctx, Id::new("mark"), to, 100.0, true))
        };
        assert_eq!(at(1.0, 10.0), 10.0, "the first time it is there at once");
        assert_eq!(at(2.0, 50.0), 10.0);
        let early = at(2.05, 50.0);
        let late = at(2.15, 50.0);
        assert!(10.0 < early && early < late && late < 50.0);
        // turning round on the way does not jump
        assert_eq!(at(2.15, 10.0), late);
        assert_eq!(at(3.0, 10.0), 10.0);
        assert_eq!(at(3.01, 5000.0), 5000.0, "too far to follow with the eye");
    }
}
