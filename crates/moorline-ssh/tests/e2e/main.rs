//! e2e tests of `SshSessionManager` against the docker testenv (`testenv/README.md`):
//!
//! ```bash
//! docker compose -p moorline -f testenv/docker-compose.yml up -d --build --wait
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-ssh -- --ignored
//! ```
//!
//! The servers are shared: files a test leaves are named `p1-*` and removed again, and dropped
//! connections go through a local relay, never through the servers, so other tests' sessions
//! stay up. One test binary, so every test shares the rig and the log capture.

mod agent;
mod auth;
mod common;
mod corpus;
mod exec;
mod leases;
mod local_server;
mod proxy;
mod secrets;
mod session;
