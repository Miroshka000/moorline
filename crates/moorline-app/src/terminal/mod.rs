//! Terminal tabs on the `moorline-ui-term` view: how a shell's state looks on the tab strip,
//! and files dropped on a remote shell, uploaded into its folder.

mod dropped_files;
mod shell_look;

pub use dropped_files::*;
pub use shell_look::*;
