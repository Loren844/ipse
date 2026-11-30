//! Core library of Ipse.
//!
//! Ipse keeps a person's memory (facts, memories, habits, data from their services)
//! in an open, local vault, and exposes it to any AI through MCP with per-category rights.
//!
//! The formats this crate implements are specified in `docs/spec/`:
//! the vault, the raw journal, the connector protocol and the rights model.

pub mod connector;
pub mod duplicates;
pub mod error;
pub mod journal;
pub mod materialize;
pub mod notes;
pub mod proposals;
pub mod reminders;
pub mod rights;
pub mod seal;
pub mod search;
pub mod slug;
pub mod summaries;
pub mod sync;
pub mod tasks;
pub mod time;
pub mod vault;

pub use error::{Error, Result};
