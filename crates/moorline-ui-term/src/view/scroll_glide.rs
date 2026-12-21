use super::TerminalView;
use gpui::{Context, SpringConfig, SpringState, Window};
use std::time::Instant;

/// How long the way of one notch of the wheel feels, in seconds.
const PERIOD: f32 = 0.3;
/// This close to the line it was sent to, in lines, it has arrived.
const ARRIVED: f32 = 0.2;

/// The scrollback on its way after the wheel turned: it runs there line by line and slows down
/// instead of jumping by three lines at once.
#[derive(Debug)]
pub(super) struct ScrollGlide {
    lines: SpringState,
    to: f32,
    stepped: Instant,
    /// The offset it set last. Anything else that scrolls (the keyboard, the scrollbar, output)
    /// ends the way.
    set: usize,
}

impl ScrollGlide {
    /// Sets out from offset `from` at `now`.
    pub fn new(from: usize, now: Instant) -> Self {
        Self {
            lines: SpringState {
                position: from as f32,
                velocity: 0.,
            },
            to: from as f32,
            stepped: now,
            set: from,
        }
    }

    /// Goes `lines` further back (or forward) than it was going to; `longest` is the offset of
    /// the oldest line.
    pub fn send(&mut self, lines: i64, longest: usize) {
        self.to = (self.to + lines as f32).clamp(0., longest as f32);
    }

    /// Goes on to `now`: the offset there, and whether it has arrived.
    pub fn go_on(&mut self, now: Instant) -> (usize, bool) {
        let seconds = now.saturating_duration_since(self.stepped).as_secs_f32();
        self.stepped = now;
        self.lines = spring().step(self.lines, self.to, seconds);
        let arrived = (self.lines.position - self.to).abs() < ARRIVED;
        let at = if arrived {
            self.to
        } else {
            self.lines.position
        };
        self.set = at.round().max(0.) as usize;
        (self.set, arrived)
    }
}

fn spring() -> SpringConfig {
    let frequency = std::f32::consts::TAU / PERIOD;
    SpringConfig::new(frequency * frequency, 2. * frequency, 1.)
}

impl TerminalView {
    /// The wheel turned by `lines` (positive: up into older output).
    pub(super) fn send_scrollback(&mut self, lines: i64, cx: &mut Context<Self>) {
        let (offset, longest) = {
            let model = self.model.lock();
            (model.scroll_offset(), model.scrollback_len())
        };
        let now = cx.background_executor().now();
        let glide = self.pointer.scroll_glide.take();
        let mut glide = glide
            .filter(|glide| glide.set == offset)
            .unwrap_or_else(|| ScrollGlide::new(offset, now));
        glide.send(lines, longest);
        self.pointer.scroll_glide = Some(glide);
        cx.notify();
    }

    /// Moves the scrollback on, before this frame reads the model.
    pub(super) fn run_scrollback(&mut self, window: &Window, cx: &Context<Self>) {
        let Some(glide) = &mut self.pointer.scroll_glide else {
            return;
        };
        let mut model = self.model.lock();
        if model.scroll_offset() != glide.set {
            self.pointer.scroll_glide = None;
            return;
        }
        let (offset, arrived) = glide.go_on(cx.background_executor().now());
        if offset != model.scroll_offset() {
            model.scroll_to(offset);
        }
        if arrived {
            self.pointer.scroll_glide = None;
        } else {
            window.request_animation_frame();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn three_lines_come_one_after_another() {
        let mut now = Instant::now();
        let mut glide = ScrollGlide::new(0, now);
        glide.send(3, 100);
        let mut seen = vec![0];
        for _ in 0..60 {
            now += Duration::from_millis(16);
            let (offset, arrived) = glide.go_on(now);
            if seen.last() != Some(&offset) {
                seen.push(offset);
            }
            if arrived {
                break;
            }
        }
        assert_eq!(seen, [0, 1, 2, 3]);
    }

    #[test]
    fn it_stops_at_the_oldest_line_and_at_the_screen() {
        let mut glide = ScrollGlide::new(2, Instant::now());
        glide.send(90, 10);
        assert_eq!(glide.to, 10.);
        glide.send(-90, 10);
        assert_eq!(glide.to, 0.);
    }
}
