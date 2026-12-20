use super::{Question, open_question_dialog};
use crate::hosts::HostDirectory;
use gpui::{Context, Entity, Task, Window};
use std::collections::VecDeque;
use tokio::sync::mpsc;

/// Shows the core's questions one at a time as modal dialogs, in the order they came.
pub struct QuestionDesk {
    queue: VecDeque<Question>,
    showing: bool,
    directory: Entity<HostDirectory>,
    _inbox: Task<()>,
}

impl QuestionDesk {
    pub fn new(
        mut inbox: mpsc::UnboundedReceiver<Question>,
        directory: Entity<HostDirectory>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let listener = cx.spawn_in(window, async move |this, cx| {
            while let Some(question) = inbox.recv().await {
                let queued = this.update_in(cx, |this, window, cx| {
                    this.queue.push_back(question);
                    this.show_next(window, cx);
                });
                if queued.is_err() {
                    break;
                }
            }
        });
        Self {
            queue: VecDeque::new(),
            showing: false,
            directory,
            _inbox: listener,
        }
    }

    /// Questions waiting behind the one on screen.
    pub fn waiting(&self) -> usize {
        self.queue.len()
    }

    pub fn is_showing(&self) -> bool {
        self.showing
    }

    /// The dialog on screen was answered or dismissed.
    pub fn closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.showing = false;
        self.show_next(window, cx);
    }

    fn show_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing {
            return;
        }
        let Some(question) = self.queue.pop_front() else {
            return;
        };
        self.showing = true;
        let host_label = self
            .directory
            .read(cx)
            .host(question.host())
            .map(|host| host.label.clone())
            .unwrap_or_default();
        let desk = cx.weak_entity();
        open_question_dialog(question, host_label, desk, window, cx);
    }
}
