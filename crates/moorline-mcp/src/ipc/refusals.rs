//! Refusal texts the server sends and the client recognizes (both sides live in this crate).

use moorline_api::KError;

/// `HelloErr` for a wrong token.
pub(crate) const BAD_TOKEN: &str = "invalid agent token";

/// `HelloErr`, and the error of a request, while a headless instance hands the endpoint over to
/// a GUI. The request did not run: the same call may go to the app that takes over.
pub(crate) const HANDING_OVER: &str = "Moorline is switching to the app window; call again";

/// The error a request gets while the server hands over.
pub(crate) fn handing_over() -> KError {
    KError::Connection(HANDING_OVER.to_owned())
}

/// Whether `error` says the call did not run because the server was handing over.
pub(crate) fn is_handing_over(error: &KError) -> bool {
    matches!(error, KError::Connection(message) if message == HANDING_OVER)
}

/// Whether a failed `Hello` may simply be tried again: the app refused it while handing over,
/// or dropped or reset the connection. Only `Hello` was sent. No answer at all (`Timeout`) is
/// not retried: Moorline answers at once, so whatever holds the endpoint will not answer later.
pub(crate) fn hello_retryable(error: &KError) -> bool {
    matches!(error, KError::Disconnected | KError::Io(_))
}
