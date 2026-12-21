//! `moorline_core::open` wires the real backends together: these tests use nothing but the `Core`
//! it returns, as the app does. `offline` needs nothing else; `testenv` needs the docker testenv
//! (`testenv/README.md`) and is ignored by default:
//!
//! ```bash
//! docker compose -p moorline -f testenv/docker-compose.yml up -d --build --wait
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-core -- --ignored
//! ```
//!
//! The servers are shared with other tests: what a test leaves on them is named `i1-*` and removed
//! again, and connections are dropped through a local relay, never on the servers.

mod offline;
mod support;
mod testenv;
