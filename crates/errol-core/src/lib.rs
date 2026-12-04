//! Core of the physical data diagram editor: model, DBMS dialects, layout,
//! exports and model checks. Contains no GUI code.

pub mod check;
pub mod dialect;
pub mod export;
pub mod geom;
pub mod io;
pub mod model;
pub mod naming;
pub mod ops;
pub mod revert;
pub mod route;
pub mod scene;

pub use dialect::Dialect;
pub use model::*;
