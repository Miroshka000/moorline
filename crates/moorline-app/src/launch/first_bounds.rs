use gpui::{App, Bounds, Pixels, Size, px, size};

/// Size of a new window where the screen has room for it.
const WINDOW_SIZE: Size<Pixels> = size(px(1600.), px(960.));
/// How much of a smaller screen a new window takes.
const SCREEN_SHARE: f32 = 0.94;

/// Where a new window opens: in the middle of the main screen, inside what the taskbar or the
/// dock leaves free.
pub(super) fn first_bounds(cx: &App) -> Bounds<Pixels> {
    match cx.primary_display() {
        Some(screen) => centered_in(screen.visible_bounds()),
        None => Bounds::centered(None, WINDOW_SIZE, cx),
    }
}

fn centered_in(screen: Bounds<Pixels>) -> Bounds<Pixels> {
    let room = screen.size.map(|side| side * SCREEN_SHARE);
    let window = WINDOW_SIZE.min(&room);
    Bounds::centered_at(screen.center(), window)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::point;

    #[test]
    fn a_large_screen_shows_the_whole_window_in_its_middle() {
        let screen = Bounds::new(point(px(0.), px(0.)), size(px(1920.), px(1032.)));
        let window = centered_in(screen);
        assert_eq!(window.size, WINDOW_SIZE);
        assert_eq!(window.center(), screen.center());
    }

    #[test]
    fn a_small_screen_keeps_the_window_inside_it() {
        // A laptop whose taskbar is on top.
        let screen = Bounds::new(point(px(0.), px(40.)), size(px(1366.), px(728.)));
        let window = centered_in(screen);
        assert!(window.size.width < screen.size.width);
        assert!(window.top() > screen.top() && window.bottom() < screen.bottom());
    }
}
