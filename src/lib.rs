//! greader-compat-checker: autonomous black-box conformance suite for the
//! Google Reader (GReader) API.
//!
//! The crate is target-agnostic: it only speaks the GReader protocol
//! (ClientLogin, /reader/api/0/*, GoogleLogin header, T token) plus the minimal
//! HTTP needed to serve its own fixture feeds. Everything target-specific lives
//! in external orchestrator scripts (targets/).

pub mod checks;
pub mod client;
pub mod fixtures;
pub mod report;
pub mod rules;
pub mod runner;

pub use client::{Client, Response};
pub use report::{Report, RuleResult, Status};
pub use runner::{Config, run};
