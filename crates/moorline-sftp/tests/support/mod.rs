//! Shared by the test binaries: in-memory SFTP servers behind the testkit's fake sessions, a
//! russh session manager for the docker testenv, cuttable streams and test data. Each binary
//! uses only part of it.
#![allow(dead_code)]

pub mod cuttable;
pub mod data;
pub mod env_world;
pub mod memory;
pub mod rss;
pub mod served;
pub mod testenv;
pub mod transfers;
pub mod world;
