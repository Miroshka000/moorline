//! The model against reference streams: vttest-style screen tests, output recorded on the
//! testenv servers (`ls --color`, procps `top`, busybox `vi`), an htop frame, and a frame with
//! a Sixel and a Kitty image.

mod common;

#[path = "reference_streams/htop.rs"]
mod htop;
#[path = "reference_streams/images.rs"]
mod images;
#[path = "reference_streams/recorded.rs"]
mod recorded;
#[path = "reference_streams/vttest.rs"]
mod vttest;
