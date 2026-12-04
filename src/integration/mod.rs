//! The Laravel Rust integration, behind the `laravel` feature.
//!
//! Everything that touches the framework's API lives in this module so beta changes stay local. The core
//! ([`crate::ModelFilter`], [`crate::Input`], [`crate::generator`]) never depends on it.

mod command;
mod config;
mod filterable;
mod provider;
mod relation;
mod scopes;

pub use command::MakeModelFilter;
pub use config::EloquentFilterConfig;
pub use filterable::{Filterable, Filtered};
pub use provider::ModelFilterServiceProvider;
pub use relation::{Conditions, RelationFilter};
pub use scopes::FilterScopes;
