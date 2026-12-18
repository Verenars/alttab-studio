//! macOS adapters for the window switcher.
//!
//! The desktop catalog returns portable [`alttab_core::Window`] values.
//! Native handles for accessibility, capture and notification delivery stay
//! scoped to their respective operations. The application owns presentation,
//! the main event loop and decisions about when to prompt for access.

#![deny(missing_docs)]

pub mod accessibility;
pub mod catalog;
pub mod focus;
pub mod hotkeys;
pub mod permissions;
pub mod preferences;
pub mod preview;
