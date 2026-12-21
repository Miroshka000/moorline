//! Choosing a file with the system dialog.

use gpui::{AsyncWindowContext, Context, Entity, PathPromptOptions, WeakEntity, Window};
use gpui_component::input::InputState;

/// Asks the system for one file and puts its path into `input`, then calls `then`. Nothing
/// happens when the user cancels.
pub fn pick_file_into<V: 'static>(
    input: Entity<InputState>,
    window: &Window,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, &mut Window, &mut Context<V>) + 'static,
) {
    let answer = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: None,
    });
    cx.spawn_in(
        window,
        async move |view: WeakEntity<V>, cx: &mut AsyncWindowContext| {
            let Ok(Ok(Some(paths))) = answer.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let path = path.to_string_lossy().into_owned();
            // The panel may have closed while the dialog was open.
            let _closed = view.update_in(cx, |view, window, cx| {
                input.update(cx, |input, cx| input.set_value(path, window, cx));
                then(view, window, cx);
            });
        },
    )
    .detach();
}
