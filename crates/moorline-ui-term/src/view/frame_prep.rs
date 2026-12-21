//! Each frame: fit the grid to the element, resize the model and the shell when the grid
//! changed, read the model under one lock and build what the element paints.

use super::TerminalView;
use super::state::CellMeasure;
use crate::render::{
    CellMetrics, CursorCell, FrameCaches, FrameLayout, GridGeometry, GridView, Overlays,
    PreparedFrame, RowStyle, ScrollbarLayout, Snapshot, TermPalette, TerminalFont, build_frame,
    padding_for,
};
use crate::search::Viewport;
use gpui::{App, Bounds, Context, CursorStyle, Pixels, Window};
use gpui_component::ActiveTheme;
use moorline_api::term::{MouseReporting, TermSize};
use std::rc::Rc;

impl TerminalView {
    pub(crate) fn prepare_frame(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Rc<PreparedFrame> {
        let palette = TermPalette::from_theme(cx.theme());
        self.report_theme_colours(&palette);
        let font = self.terminal_font(cx);
        let metrics = self.cell_metrics(&font, window);
        let geometry = self.fit_grid(bounds, &font, metrics, window);
        self.run_scrollback(window, cx);
        let snapshot = Snapshot::read(self.model.lock().as_mut(), self.draw.snapshot.as_ref());
        let layout = FrameLayout {
            geometry,
            baseline: metrics.baseline,
            scrollbar_thumb: self.place_scrollbar(bounds, &snapshot.viewport),
        };
        let style = RowStyle {
            palette,
            font: font.font(),
            font_size: font.size,
            cell_width: metrics.size.width,
        };
        let mut frame = self.build(&snapshot, &style, layout, window);
        self.glide_cursor(&mut frame, &snapshot, window, cx);
        let frame = Rc::new(frame);
        self.drop_unused_images(&snapshot, window);
        self.draw.snapshot = Some(snapshot);
        self.draw.frame = Some(frame.clone());
        frame
    }

    /// Lets the cursor glide to its cell. In a full-screen app it goes where it has to at once:
    /// such an app draws with it all over the screen.
    fn glide_cursor(
        &mut self,
        frame: &mut PreparedFrame,
        snapshot: &Snapshot,
        window: &Window,
        cx: &App,
    ) {
        let still = cx.reduce_motion() || !self.focused || self.model.lock().is_alt_screen();
        let glide = &mut self.draw.cursor_glide;
        let Some(cursor) = frame.cursor.as_mut().filter(|_| !still) else {
            return glide.forget();
        };
        let cell = CursorCell {
            row: snapshot.cursor.row,
            col: snapshot.cursor.col,
        };
        let view = GridView {
            cols: frame.geometry.cols,
            rows: frame.geometry.rows,
            scroll_offset: snapshot.viewport.scroll_offset,
        };
        let now = cx.background_executor().now();
        if glide.follow(cursor, cell, view, &frame.geometry, now) {
            window.request_animation_frame();
        }
    }

    /// Lays out the scrollbar; the thumb, when it shows.
    fn place_scrollbar(
        &mut self,
        bounds: Bounds<Pixels>,
        viewport: &Viewport,
    ) -> Option<Bounds<Pixels>> {
        let scrollbar = ScrollbarLayout::new(bounds, *viewport);
        let shown = self.scrollbar_visible(viewport, scrollbar.as_ref());
        self.draw.scrollbar = scrollbar;
        scrollbar.filter(|_| shown).map(|s| s.thumb)
    }

    /// The frame of `snapshot` with what the view draws over the model's content.
    fn build(
        &mut self,
        snapshot: &Snapshot,
        style: &RowStyle,
        layout: FrameLayout,
        window: &Window,
    ) -> PreparedFrame {
        let overlays = Overlays {
            block_selection: self.pointer.block_selection,
            search: self.search.as_ref().map(|search| &search.results),
            cursor_on: self.blink_on,
            focused: self.focused,
            hovered_link: self.pointer.hovered_link.as_ref().map(|l| l.cells()),
            marked_text: self.marked_text.as_deref(),
        };
        let caches = FrameCaches {
            rows: &mut self.draw.row_cache,
            images: &mut self.draw.image_cache,
        };
        build_frame(
            snapshot,
            &overlays,
            style,
            layout,
            caches,
            window.text_system(),
        )
    }

    /// Places the grid in `bounds` and resizes the model and the shell to it.
    fn fit_grid(
        &mut self,
        bounds: Bounds<Pixels>,
        font: &TerminalFont,
        metrics: CellMetrics,
        window: &Window,
    ) -> GridGeometry {
        let padding = padding_for(window.rem_size(), font.padding_rem);
        let geometry = GridGeometry::fit(bounds, padding, metrics.size);
        self.apply_size(geometry.term_size());
        self.draw.geometry = Some(geometry);
        geometry
    }

    /// Images that left the screen leave the GPU atlas too.
    fn drop_unused_images(&mut self, snapshot: &Snapshot, window: &mut Window) {
        let shown: Vec<u64> = snapshot.images.iter().map(|image| image.image_id).collect();
        for image in self.draw.image_cache.retain(&shown) {
            if let Err(error) = window.drop_image(image) {
                tracing::debug!(%error, "terminal image texture could not be dropped");
            }
        }
    }

    /// The pointer over the grid: a hand over a link that would open, an arrow while a
    /// full-screen app takes the mouse, a text cursor otherwise.
    pub(crate) fn pointer_style(&self) -> CursorStyle {
        if self.pointer.hovered_link.is_some() {
            CursorStyle::PointingHand
        } else if self.mouse_reporting() != MouseReporting::Off {
            CursorStyle::Arrow
        } else {
            CursorStyle::IBeam
        }
    }

    pub(super) fn mouse_reporting(&self) -> MouseReporting {
        self.model.lock().mouse_reporting()
    }

    fn scrollbar_visible(&self, viewport: &Viewport, layout: Option<&ScrollbarLayout>) -> bool {
        let Some(layout) = layout else {
            return false;
        };
        viewport.scroll_offset > 0
            || self.pointer.scrollbar_drag.is_some()
            || self
                .pointer
                .position
                .is_some_and(|pointer| layout.near(pointer.x))
    }

    fn terminal_font(&mut self, cx: &App) -> TerminalFont {
        if let Some(font) = &self.draw.font {
            return font.clone();
        }
        let settings = self.core.settings.get();
        let installed = cx.text_system().all_font_names();
        let font = TerminalFont::from_settings(&settings, &installed, &cx.theme().mono_font_family);
        self.draw.font = Some(font.clone());
        font
    }

    fn cell_metrics(&mut self, font: &TerminalFont, window: &Window) -> CellMetrics {
        if let Some(cell) = self.draw.cell.as_ref().filter(|cell| cell.font == *font) {
            return cell.metrics;
        }
        let metrics = font.measure(window.text_system());
        self.draw.cell = Some(CellMeasure {
            font: font.clone(),
            metrics,
        });
        metrics
    }

    /// Resizes the model and tells the shell when the grid changed.
    fn apply_size(&mut self, size: TermSize) {
        {
            let mut model = self.model.lock();
            if model.size() == size {
                return;
            }
            model.resize(size);
        }
        if let Some(writer) = &self.shell.writer
            && !writer.resize(size)
        {
            tracing::debug!("shell gone before a resize");
        }
    }
}
