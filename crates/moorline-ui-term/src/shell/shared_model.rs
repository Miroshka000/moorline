//! The terminal model behind a lock shared by the output task and the view. The model is `Send`
//! but not `Sync`; output is fed in chunks of at most `ADVANCE_CHUNK_BYTES` and the lock is
//! handed over between chunks, so a burst of output never stalls a frame for long.

use moorline_api::term::{ADVANCE_CHUNK_BYTES, Outbound, TerminalModel};
use parking_lot::{Mutex, MutexGuard};
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct SharedModel(Arc<Mutex<Box<dyn TerminalModel>>>);

impl SharedModel {
    pub(crate) fn new(model: Box<dyn TerminalModel>) -> Self {
        Self(Arc::new(Mutex::new(model)))
    }

    /// Locks the model. Never hold the guard across an `.await`.
    pub(crate) fn lock(&self) -> MutexGuard<'_, Box<dyn TerminalModel>> {
        self.0.lock()
    }

    /// Runs `f` on the model and hands the lock on fairly: for a background reader (the search)
    /// that comes back for more right away.
    pub(crate) fn read<R>(&self, f: impl FnOnce(&dyn TerminalModel) -> R) -> R {
        let model = self.0.lock();
        let result = f(model.as_ref());
        MutexGuard::unlock_fair(model);
        result
    }

    /// Feeds `bytes` chunk by chunk and returns what the model wants written back.
    pub(crate) fn advance(&self, bytes: &[u8]) -> Outbound {
        let mut reply = Vec::new();
        for chunk in bytes.chunks(ADVANCE_CHUNK_BYTES) {
            let mut model = self.0.lock();
            reply.extend(model.advance(chunk));
            // Fair unlock: a frame waiting for the lock gets it before the next chunk.
            MutexGuard::unlock_fair(model);
        }
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::term::{
        CommandZone, Cursor, CursorShape, Damage, GridPoint, ImagePlacement, Key, Line, Modifiers,
        MouseAction, MouseButton, MouseReporting, SearchMatch, SelectionMode, TermEvent, TermSize,
    };

    /// Records the size of every `advance` call.
    struct ChunkRecorder {
        chunks: Arc<std::sync::Mutex<Vec<usize>>>,
    }

    impl TerminalModel for ChunkRecorder {
        fn advance(&mut self, bytes: &[u8]) -> Outbound {
            self.chunks.lock().unwrap().push(bytes.len());
            b"ok".to_vec()
        }
        fn resize(&mut self, _: TermSize) {}
        fn size(&self) -> TermSize {
            TermSize {
                cols: 80,
                rows: 24,
                cell_width_px: 8,
                cell_height_px: 16,
            }
        }
        fn visible_lines(&self) -> Vec<Line> {
            Vec::new()
        }
        fn images(&self) -> Vec<ImagePlacement> {
            Vec::new()
        }
        fn cursor(&self) -> Cursor {
            Cursor {
                row: 0,
                col: 0,
                shape: CursorShape::Block,
                blinking: false,
            }
        }
        fn take_damage(&mut self) -> Damage {
            Damage::default()
        }
        fn take_events(&mut self) -> Vec<TermEvent> {
            Vec::new()
        }
        fn title(&self) -> String {
            String::new()
        }
        fn is_alt_screen(&self) -> bool {
            false
        }
        fn encode_key(&self, _: &Key, _: Modifiers) -> Outbound {
            Vec::new()
        }
        fn encode_paste(&self, _: &str) -> Outbound {
            Vec::new()
        }
        fn encode_mouse(
            &self,
            _: MouseButton,
            _: MouseAction,
            _: GridPoint,
            _: Modifiers,
        ) -> Option<Outbound> {
            None
        }
        fn mouse_reporting(&self) -> MouseReporting {
            MouseReporting::Off
        }
        fn encode_focus(&self, _: bool) -> Option<Outbound> {
            None
        }
        fn scrollback_len(&self) -> usize {
            0
        }
        fn scroll_offset(&self) -> usize {
            0
        }
        fn scroll_to(&mut self, _: usize) {}
        fn select(&mut self, _: GridPoint, _: GridPoint, _: SelectionMode) {}
        fn clear_selection(&mut self) {}
        fn selection_text(&self) -> Option<String> {
            None
        }
        fn selection_range(&self) -> Option<(GridPoint, GridPoint)> {
            None
        }
        fn search(&self, _: &str, _: bool, _: bool) -> Vec<SearchMatch> {
            Vec::new()
        }
        fn hyperlink_at(&self, _: GridPoint) -> Option<Arc<str>> {
            None
        }
        fn command_zones(&self) -> Vec<CommandZone> {
            Vec::new()
        }
        fn text_in_rows(&self, _: i64, _: i64) -> String {
            String::new()
        }
    }

    #[test]
    fn output_is_fed_in_bounded_chunks() {
        let chunks = Arc::new(std::sync::Mutex::new(Vec::new()));
        let shared = SharedModel::new(Box::new(ChunkRecorder {
            chunks: chunks.clone(),
        }));
        let burst = vec![b'x'; ADVANCE_CHUNK_BYTES * 2 + 10];
        assert_eq!(shared.advance(&burst), b"okokok");
        assert_eq!(
            *chunks.lock().unwrap(),
            vec![ADVANCE_CHUNK_BYTES, ADVANCE_CHUNK_BYTES, 10]
        );
    }
}
