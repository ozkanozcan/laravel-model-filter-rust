use ::laravel::db::{Builder, IntoColumn};

/// The `whereLike`, `whereBeginsWith` and `whereEndsWith` scopes of the PHP `Filterable` trait, on any query.
///
/// Unlike the PHP scopes the value is escaped: `%` and `_` in it match only themselves.
///
/// ```ignore
/// use laravel_model_filter::FilterScopes as _;
///
/// let users = User::query().where_like("name", "ada").where_begins_with("email", "ada@");
/// ```
pub trait FilterScopes: Sized {
    /// `WHERE column LIKE %value%`.
    #[must_use]
    fn where_like(self, column: impl IntoColumn, value: &str) -> Self;

    /// `WHERE column LIKE value%`.
    #[must_use]
    fn where_begins_with(self, column: impl IntoColumn, value: &str) -> Self;

    /// `WHERE column LIKE %value`.
    #[must_use]
    fn where_ends_with(self, column: impl IntoColumn, value: &str) -> Self;
}

impl<M> FilterScopes for Builder<M> {
    fn where_like(self, column: impl IntoColumn, value: &str) -> Self {
        self.filter(column.into_column().contains(value))
    }

    fn where_begins_with(self, column: impl IntoColumn, value: &str) -> Self {
        self.filter(column.into_column().starts_with(value))
    }

    fn where_ends_with(self, column: impl IntoColumn, value: &str) -> Self {
        self.filter(column.into_column().ends_with(value))
    }
}
