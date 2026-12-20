//! The model against reference streams: real output recorded through a pty (`ls --color`,
//! procps `top`, busybox `vi` on testenv; htop and vttest's cursor-movement menu in a Debian
//! container), hand-written screens in the style of vttest's other menus, and a frame with a
//! Sixel and a Kitty image.

mod common;

#[path = "reference_streams/htop.rs"]
mod htop;
#[path = "reference_streams/images.rs"]
mod images;
#[path = "reference_streams/recorded.rs"]
mod recorded;
#[path = "reference_streams/vttest.rs"]
mod vttest;
#[path = "reference_streams/vttest_recorded.rs"]
mod vttest_recorded;
