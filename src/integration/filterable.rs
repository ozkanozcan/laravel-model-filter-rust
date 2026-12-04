use ::laravel::db::Builder;
use ::laravel::model::Model;
use ::laravel::pagination::{Paginator, SimplePaginator};

use super::config::EloquentFilterConfig;
use crate::filter::ModelFilter;
use crate::input::Input;

/// A model that has a filter: the counterpart of the PHP `Filterable` trait.
///
/// ```ignore
/// impl Filterable for User {
///     fn filter_query() -> Builder<Self> { User::query() }
///
///     fn model_filter() -> ModelFilter<Builder<Self>> {
///         ModelFilter::new()
///             .method("name", |query, value| query.filter(User::name.contains(text(value))))
///             .method("company", |query, value| query.filter(User::company_id.eq(number(value))))
///     }
/// }
///
/// let users = User::filter(input).get().await?;
/// let page = User::filter(input).paginate_filter(None).await?;
/// ```
pub trait Filterable: Model {
    /// A query on the model's table, normally `User::query()`.
    fn filter_query() -> Builder<Self>;

    /// The filter of this model (`modelFilter()` of the PHP package, which also guessed a class name from the model
    /// name; Rust has no reflection, so it is explicit).
    fn model_filter() -> ModelFilter<Builder<Self>>;

    /// Filter the model with the input (`User::filter($input)`), using [`model_filter`](Self::model_filter).
    fn filter(input: impl Into<Input>) -> Filtered<Self> {
        Self::filter_with(input, Self::model_filter())
    }

    /// Filter the model with another filter (`User::filter($input, AdminFilter::class)`, the "dynamic filters" of
    /// the PHP package).
    fn filter_with(input: impl Into<Input>, filter: ModelFilter<Builder<Self>>) -> Filtered<Self> {
        Filtered::new(Self::filter_query(), input, &filter)
    }
}

/// A filtered query together with the input that was used. It is what `Model::filter(input)` returns.
///
/// The query is open: [`query`](Self::query) and [`into_query`](Self::into_query) give the `Builder`, to chain more
/// clauses before running it. [`paginate_filter`](Self::paginate_filter) and
/// [`simple_paginate_filter`](Self::simple_paginate_filter) keep the filters in the page links.
#[derive(Debug, Clone)]
#[must_use = "a filtered query does nothing until it runs"]
pub struct Filtered<M: Model> {
    query: Builder<M>,
    input: Input,
}

impl<M: Model> Filtered<M> {
    /// Filter `query` with `filter` and `input` (the `filter` scope of the PHP package, on any query).
    pub fn new(query: Builder<M>, input: impl Into<Input>, filter: &ModelFilter<Builder<M>>) -> Self {
        let applied = filter.handle(query, input.into());

        Self {
            query: applied.query,
            input: applied.input,
        }
    }

    /// The input that was used: without the empty values, and without values a `setup` pushed (`$filtered`).
    #[must_use]
    pub fn input(&self) -> &Input {
        &self.input
    }

    /// The filtered query.
    pub fn query(&self) -> &Builder<M> {
        &self.query
    }

    /// The filtered query, to chain more clauses.
    pub fn into_query(self) -> Builder<M> {
        self.query
    }

    /// Change the query, for example to add an order: `.scope(|query| query.order_by(User::name.asc()))`.
    pub fn scope(mut self, clauses: impl FnOnce(Builder<M>) -> Builder<M>) -> Self {
        self.query = clauses(self.query);
        self
    }

    /// Run the query and return the models.
    ///
    /// # Errors
    ///
    /// The error of the query.
    pub async fn get(&self) -> ::laravel::Result<Vec<M>> {
        self.query.get().await
    }

    /// Run the query and return the first model.
    ///
    /// # Errors
    ///
    /// The error of the query.
    pub async fn first(&self) -> ::laravel::Result<Option<M>> {
        self.query.first().await
    }

    /// Paginate the query with the filters appended to the page links (`paginateFilter`).
    ///
    /// `per_page` of `None` or `0` uses [`EloquentFilterConfig::paginate_limit`] (15 by default). The page number
    /// comes from the request like in `Builder::paginate`.
    ///
    /// # Errors
    ///
    /// The error of the query.
    pub async fn paginate_filter(&self, per_page: impl Into<Option<u64>>) -> ::laravel::Result<Paginator<M>> {
        let per_page = page_size(per_page.into());

        Ok(self
            .query
            .paginate(per_page)
            .await?
            .appends(self.input.to_query_pairs()))
    }

    /// Like [`paginate_filter`](Self::paginate_filter), reading the page number from the `page_name` query
    /// parameter (`$pageName`) or from `page` when it is given.
    ///
    /// # Errors
    ///
    /// The error of the query.
    pub async fn paginate_filter_named(
        &self,
        per_page: impl Into<Option<u64>>,
        page_name: &str,
        page: impl Into<Option<u64>>,
    ) -> ::laravel::Result<Paginator<M>> {
        let per_page = page_size(per_page.into());

        Ok(self
            .query
            .paginate(per_page)
            .page_name(page_name)
            .page(page)
            .await?
            .appends(self.input.to_query_pairs()))
    }

    /// Paginate without counting every row, with the filters appended to the page links (`simplePaginateFilter`).
    ///
    /// # Errors
    ///
    /// The error of the query.
    pub async fn simple_paginate_filter(
        &self,
        per_page: impl Into<Option<u64>>,
    ) -> ::laravel::Result<SimplePaginator<M>> {
        let per_page = page_size(per_page.into());

        Ok(self
            .query
            .simple_paginate(per_page)
            .await?
            .appends(self.input.to_query_pairs()))
    }

    /// Like [`simple_paginate_filter`](Self::simple_paginate_filter), with a page parameter name and an explicit
    /// page.
    ///
    /// # Errors
    ///
    /// The error of the query.
    pub async fn simple_paginate_filter_named(
        &self,
        per_page: impl Into<Option<u64>>,
        page_name: &str,
        page: impl Into<Option<u64>>,
    ) -> ::laravel::Result<SimplePaginator<M>> {
        let per_page = page_size(per_page.into());

        Ok(self
            .query
            .simple_paginate(per_page)
            .page_name(page_name)
            .page(page)
            .await?
            .appends(self.input.to_query_pairs()))
    }
}

fn page_size(per_page: Option<u64>) -> u64 {
    match per_page {
        Some(size) if size > 0 => size,
        _ => EloquentFilterConfig::current().limit(),
    }
}
