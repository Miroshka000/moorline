//! The left column: pages (SFTP, keys, forwards, snippets, known hosts, journal, settings) and
//! the hosts (groups, tags, search), folding to icons.

mod column_fold;
mod column_pages;
mod column_row;
mod group_rows;
mod host_list;
mod host_menus;
mod host_rows;
mod host_sidebar;
mod host_tree;
mod short_names;

pub use column_fold::*;
pub use column_pages::*;
pub use host_menus::*;
pub use host_sidebar::*;
pub use host_tree::*;
pub use short_names::*;

use column_row::{PLATE_INSET, column_row};
use gpui::{Pixels, px};

/// Left padding of a row, and the extra indent of each nesting level.
const ROW_INDENT: Pixels = px(12.);
const LEVEL_INDENT: Pixels = px(12.);

/// Where the content of a row starts at this nesting level.
fn indent(depth: usize) -> Pixels {
    ROW_INDENT + LEVEL_INDENT * depth as f32
}
