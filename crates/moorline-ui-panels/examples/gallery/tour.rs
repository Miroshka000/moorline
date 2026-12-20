//! `--tour`: every page in the light and the dark theme, each given time to load and draw, then
//! quit. Prints how often each page was drawn; a page never drawn fails the run.

use crate::Gallery;
use crate::pages::Page;
use gpui::{AsyncWindowContext, Context, WeakEntity, Window};
use gpui_component::{Theme, ThemeMode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How long each page stays on screen: the fake core answers well within it.
const PAGE_TIME: Duration = Duration::from_millis(700);

/// Set when a page was never drawn; `main` turns it into the exit code.
static FAILED: AtomicBool = AtomicBool::new(false);

/// Whether the tour found a page that was never drawn.
pub fn failed() -> bool {
    FAILED.load(Ordering::SeqCst)
}

/// Starts the tour on the gallery's window.
pub fn start(window: &mut Window, cx: &mut Context<Gallery>) {
    cx.spawn_in(
        window,
        async move |gallery: WeakEntity<Gallery>, cx: &mut AsyncWindowContext| {
            for page in Page::ALL {
                for mode in [ThemeMode::Light, ThemeMode::Dark] {
                    if show(&gallery, page, mode, cx).await.is_none() {
                        return;
                    }
                }
            }
            // The app quits only once; nothing is left to do if it is already going.
            let _quitting = cx.update(|_, cx| cx.quit());
        },
    )
    .detach();
}

/// Opens `page` in `mode`, waits, and reports how often it was drawn. `None`: the window is
/// gone.
async fn show(
    gallery: &WeakEntity<Gallery>,
    page: Page,
    mode: ThemeMode,
    cx: &mut AsyncWindowContext,
) -> Option<()> {
    let dark = matches!(mode, ThemeMode::Dark);
    gallery
        .update_in(cx, |gallery, window, cx| {
            Theme::change(mode, Some(window), cx);
            gallery.open(page, window, cx);
        })
        .ok()?;
    cx.background_executor().timer(PAGE_TIME).await;
    let frames = gallery
        .read_with(cx, |gallery, _| gallery.frames(page, dark))
        .ok()?;
    let theme = if dark { "dark" } else { "light" };
    println!("tour: {:<12} {theme:<5} drawn {frames} times", page.slug());
    if frames == 0 {
        FAILED.store(true, Ordering::SeqCst);
    }
    Some(())
}
