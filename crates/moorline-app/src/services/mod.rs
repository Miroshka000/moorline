//! The bridge between gpui views and the core: the [`Services`] global, backend calls awaited on
//! the UI thread and the core event bus re-emitted there.

mod app_services;
mod core_call;
mod event_hub;

pub use app_services::*;
pub use core_call::*;
pub use event_hub::*;
