use super::title_strip::render_title_strip;
use super::{WORKSPACE_CONTEXT, Workspace, render_status_line};
use gpui::{
    AnimationExt as _, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled,
    Window, div,
};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_ui_panels::look::glide;

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_columns(window, cx);
        self.sail_boat(window, cx);
        let palette = self.render_palette(window, cx);
        let strip = render_title_strip(self, window, cx);
        let columns = self.render_columns(window, cx);
        let root = v_flex()
            .id("workspace")
            .key_context(WORKSPACE_CONTEXT)
            .track_focus(&self.focus)
            .relative()
            .size_full();
        self.bind_actions(root, cx)
            .child(strip)
            .child(columns)
            .child(render_status_line(self, cx))
            .children(palette)
    }
}

impl Workspace {
    /// The left column and what is right of it. The column glides open and shut; the rest has its
    /// final width from the start and is only moved, so terminals are resized once.
    fn render_columns(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let center = self.render_center(window, cx);
        let theme = cx.theme();
        let (chrome, border) = (theme.sidebar, theme.sidebar_border);
        let column = div()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .overflow_hidden()
            .bg(chrome)
            .border_r_1()
            .border_color(border)
            .child(self.sidebar.clone());
        let width = self.sidebar.read(cx).width();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .with_spring("columns", glide().to(width), move |main, shown| {
                let center = div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(shown)
                    .right(width - shown)
                    .child(center);
                main.child(column.w(shown)).child(center)
            })
    }
}
