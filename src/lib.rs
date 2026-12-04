//! Model filters for [Laravel Rust](https://laravel.com/rust): map the keys of a request's query string to filter
//! methods that narrow a query. The Rust counterpart of the PHP package `tucker-eric/eloquentfilter`.
//!
//! The crate has two layers:
//!
//! - The **core** ([`ModelFilter`], [`Input`], [`Relation`], [`generator`]) does not depend on any framework and
//!   compiles with `--no-default-features`. A filter maps input keys to methods (`company_id` calls `company`,
//!   `first_name` calls `firstName`), drops empty input, has a blacklist, a `setup` step and relation filters, and
//!   works on any query type.
//! - The **`laravel` feature** (on by default) adds the integration in [`integration`]: the [`Filterable`] model trait,
//!   `exists` relation filters on `laravel::db::Builder`, [`Filtered`] with `paginate_filter` and
//!   `simple_paginate_filter`, the `eloquentfilter` config section, [`ModelFilterServiceProvider`] and the
//!   `model:filter` command.
//!
//! ```
//! use laravel_model_filter::{Input, ModelFilter};
//!
//! let filter = ModelFilter::<Vec<String>>::new().method("company", |mut query, value| {
//!     query.push(format!("company_id = {value}"));
//!     query
//! });
//!
//! // `company_id` drops its `_id` suffix and calls `company`; the empty `name` never reaches a method.
//! let applied = filter.handle(Vec::new(), Input::new().with("company_id", 7).with("name", ""));
//!
//! assert_eq!(applied.query, ["company_id = 7"]);
//! ```

mod error;
mod filter;
pub mod generator;
mod input;
mod naming;

#[cfg(feature = "laravel")]
pub mod integration;

pub use error::{Error, Result};
pub use filter::{Applied, ModelFilter, Relation};
pub use input::Input;
pub use naming::{camel, filter_method_name, snake, studly};

#[cfg(feature = "laravel")]
pub use integration::{
    Conditions, EloquentFilterConfig, FilterScopes, Filterable, Filtered, MakeModelFilter, ModelFilterServiceProvider,
    RelationFilter,
};
