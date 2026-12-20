//! Answers to channel requests sent with `want_reply`.

use moorline_api::{KError, KResult};
use russh::client::Msg;
use russh::{Channel, ChannelMsg, ChannelReadHalf};
use std::future::Future;

/// Something channel messages come from: a whole channel or its read half.
pub(crate) trait Incoming {
    fn next(&mut self) -> impl Future<Output = Option<ChannelMsg>> + Send;
}

impl Incoming for ChannelReadHalf {
    fn next(&mut self) -> impl Future<Output = Option<ChannelMsg>> + Send {
        self.wait()
    }
}

impl Incoming for Channel<Msg> {
    fn next(&mut self) -> impl Future<Output = Option<ChannelMsg>> + Send {
        self.wait()
    }
}

/// `true` when the server accepted the request, `false` when it refused. Messages that arrive
/// before the answer (data, an exit status) are kept in `early`, in order.
pub(crate) async fn await_reply(
    channel: &mut impl Incoming,
    early: &mut Vec<ChannelMsg>,
) -> KResult<bool> {
    loop {
        match channel.next().await {
            Some(ChannelMsg::Success) => return Ok(true),
            Some(ChannelMsg::Failure) => return Ok(false),
            Some(ChannelMsg::WindowAdjusted { .. }) => {}
            Some(ChannelMsg::Close) | None => {
                return Err(KError::Remote("the server closed the channel".into()));
            }
            Some(other) => early.push(other),
        }
    }
}
