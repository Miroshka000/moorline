//! Host references, the facts the policy needs, and the tools `hosts_list` and `host_status`.

mod list;
mod resolve;
mod status;
mod status_parse;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use status::status_words;
