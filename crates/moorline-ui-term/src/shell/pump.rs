//! The output task: shell output into the model, the model's replies back to the shell, and a
//! wake-up for the view after every batch (the view redraws at most once per frame).

use super::{SharedModel, ShellWriter};
use bytes::Bytes;
use std::sync::Arc;
use tokio::sync::{Notify, mpsc};

/// Runs until the shell closes its output.
pub(crate) async fn pump_output(
    mut output: mpsc::Receiver<Bytes>,
    model: SharedModel,
    replies: ShellWriter,
    wake: Arc<Notify>,
) {
    while let Some(bytes) = output.recv().await {
        let reply = model.advance(&bytes);
        if !replies.send_reply(reply) {
            tracing::debug!("shell input closed before the terminal's reply");
        }
        wake.notify_one();
    }
    wake.notify_one();
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ssh::ShellInput;
    use moorline_api::term::TermSize;
    use moorline_testkit::FakeTerminal;

    #[tokio::test]
    async fn output_reaches_the_model_and_replies_reach_the_shell() {
        let size = TermSize {
            cols: 40,
            rows: 5,
            cell_width_px: 8,
            cell_height_px: 16,
        };
        let model = SharedModel::new(Box::new(FakeTerminal::blank(size, 100)));
        let (input, mut shell_input) = mpsc::channel(8);
        let (writer, forward) = ShellWriter::new(input);
        tokio::spawn(forward);
        let (output, output_rx) = mpsc::channel(8);
        let wake = Arc::new(Notify::new());
        let pump = tokio::spawn(pump_output(output_rx, model.clone(), writer, wake.clone()));

        output
            .send(Bytes::from_static(b"hello\r\n\x1b[6n"))
            .await
            .unwrap();
        wake.notified().await;
        drop(output);
        pump.await.unwrap();

        assert!(model.lock().text_in_rows(0, 0).contains("hello"));
        let reply = shell_input.recv().await.unwrap();
        assert!(
            matches!(&reply, ShellInput::Data(b) if b.starts_with(b"\x1b[")),
            "cursor position report goes back: {reply:?}"
        );
    }
}
