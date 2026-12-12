//! drawplus: a RISC OS Draw style vector editor core, toolkit independent.
//!
//! [`drawfile`] reads and writes Draw files, [`render`] draws them with
//! anti-aliasing, [`edit`] changes objects, [`document`] keeps history.

pub mod document;
pub mod drawfile;
pub mod edit;
pub mod fonts;
pub mod render;
pub mod text;
pub mod view;
