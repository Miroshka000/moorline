//! The pages at the top of the left column: SFTP, keys, forwards, snippets, known hosts and the
//! journal. Each opens as a workspace tab, one tab per page; settings sit at the column's bottom.

mod journal_view;
mod section;

pub use journal_view::*;
pub use section::*;
