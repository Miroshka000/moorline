//! e2e against the docker testenv: forwards over real SSH to the testenv servers. Sessions come
//! from `support::TestSsh`, a minimal russh `SessionManager` kept in this test (moorline-ssh is
//! another package); the forward manager only sees the `SessionManager` trait either way.
//! Nothing here drops other tests' connections or adds network delay: the testenv is shared.
//!
//! docker compose -f testenv/docker-compose.yml up -d --build --wait
//! cargo test -p moorline-forward -- --ignored

mod autostart;
mod conformance;
mod lifecycle;
mod local;
mod reconnect;
mod remote;
mod socks;
mod support;
