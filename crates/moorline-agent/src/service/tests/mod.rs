//! `AgentServiceImpl` on the testkit fakes: the behaviour the fake agent of the testkit pins down
//! (hidden hosts, approvals, grants, audit, routing through `dispatch`) and the P6 criteria that
//! need no server (classes, local and remote paths, folder contents, code paths, redaction).

mod approvals;
mod classes;
mod files;
mod hardening;
mod hosts_exec;
mod rig;
mod tools;
mod transfers;
