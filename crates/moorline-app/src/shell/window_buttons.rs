use gpui::{
    Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, Window,
    WindowControlArea, div, prelude::FluentBuilder as _, px,
};
use gpui_component::{Icon, IconName, Sizable as _, h_flex};

/// Width of a caption button on Windows 11.
const BUTTON_WIDTH: f32 = 46.;
/// The close button under the pointer, as everywhere on Windows.
const CLOSE_HOVER: u32 = 0xc42b1c;

/// Minimize, maximize and close for a window that draws its own title strip on Windows. Other
/// systems bring their own: `None` there.
pub fn window_buttons(hover: Hsla, window: &Window) -> Option<impl IntoElement + use<>> {
    if !cfg!(target_os = "windows") {
        return None;
    }
    let maximize = if window.is_maximized() {
        IconName::WindowRestore
    } else {
        IconName::WindowMaximize
    };
    let buttons = [
        (
            "window-minimize",
            IconName::WindowMinimize,
            WindowControlArea::Min,
        ),
        ("window-maximize", maximize, WindowControlArea::Max),
        (
            "window-close",
            IconName::WindowClose,
            WindowControlArea::Close,
        ),
    ];
    Some(
        h_flex()
            .h_full()
            .flex_none()
            .children(buttons.map(|(id, icon, area)| {
                let closes = area == WindowControlArea::Close;
                div()
                    .id(id)
                    .w(px(BUTTON_WIDTH))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    // Windows itself answers the click: it asks which button is under the pointer.
                    // Without `occlude` the strip behind would answer first, "the title: drag me".
                    .occlude()
                    .window_control_area(area)
                    .map(|button| match closes {
                        true => button.hover(|button| {
                            button.bg(gpui::rgb(CLOSE_HOVER)).text_color(gpui::white())
                        }),
                        false => button.hover(move |button| button.bg(hover)),
                    })
                    .child(Icon::new(icon).small())
            })),
    )
}
