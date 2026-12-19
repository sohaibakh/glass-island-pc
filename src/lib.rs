//! Glass Island for PC: a dynamic island for the Windows desktop.
//!
//! Everything in this library is plain Rust that also builds on Linux, so the
//! logic tests and the preview renderer share the exact drawing code that the
//! Windows app uses. The Windows shell lives in `src/win` (Windows only).

pub mod anim;
pub mod geom;
pub mod icons;
pub mod island;
pub mod render;
pub mod settings;
pub mod text;

pub use island::*;
