//! The pages at the top of the left column: SFTP, keys, forwards, snippets, known hosts and the
//! journal. Each opens as a workspace tab, one tab per page; settings sit at the column's bottom.

mod journal_row;
mod journal_text;
mod journal_view;
mod section;

use journal_row::*;
use journal_text::*;

pub use journal_view::*;
pub use section::*;
