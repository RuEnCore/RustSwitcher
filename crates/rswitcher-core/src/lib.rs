//! Platform-independent core of RustSwitcher.
//!
//! This crate contains no WinAPI calls: keyboard layout translation, the
//! typed-text buffer, temporary ignore lists and (in the next stage) the
//! decision engine live here and are covered by ordinary unit tests.

#![forbid(unsafe_code)]

pub mod buffer;
pub mod config;
pub mod defaults;
pub mod dictionary;
pub mod engine;
pub mod ignore;
pub mod keymap;
