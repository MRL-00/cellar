//! UI-framework-agnostic domain models, state, persistence, and helpers for
//! the Cellar desktop app. Nothing in this crate depends on a UI toolkit, so
//! the same logic can back any front end.

pub mod assets_data;
pub mod domain;
pub mod grid;
pub mod model;
pub mod preferences;
pub mod session;
pub mod theme_tokens;
pub mod workspace_model;
