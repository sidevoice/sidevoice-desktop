//! The modules of the build tooling (`cargo xtask`, main.rs): a library so that a step one host has no use for is
//! not dead code on it.
#![allow(clippy::disallowed_macros, reason = "build tooling prints for people")]

pub mod audit;
pub mod checks;
pub mod host_graph;
pub mod mobile;
pub mod packaging;
pub mod platform;
pub mod platform_guard;
pub mod publish;
// One file for three repositories, each with its own rustfmt settings: not reformatted.
#[rustfmt::skip]
pub mod remap;
pub mod sentry;
pub mod util;

pub type Result<T> = std::result::Result<T, String>;
