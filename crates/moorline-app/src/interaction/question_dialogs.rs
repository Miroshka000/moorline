use super::{Question, QuestionDesk, ReplySlot, host_key_dialog, prompt_dialog, signature_dialog};
use gpui::{App, WeakEntity, Window};

/// Opens the dialog for `question`; `host_label` names the host it is about.
pub fn open_question_dialog(
    question: Question,
    host_label: String,
    desk: WeakEntity<QuestionDesk>,
    window: &mut Window,
    cx: &mut App,
) {
    match question {
        Question::HostKey { question, reply } => {
            let slot = ReplySlot::new(reply, desk);
            host_key_dialog(question, host_label, slot, window, cx);
        }
        Question::Prompt { question, reply } => {
            let slot = ReplySlot::new(reply, desk);
            prompt_dialog(question, host_label, slot, window, cx);
        }
        Question::AgentSignature { question, reply } => {
            let slot = ReplySlot::new(reply, desk);
            signature_dialog(question, host_label, slot, window, cx);
        }
    }
}
