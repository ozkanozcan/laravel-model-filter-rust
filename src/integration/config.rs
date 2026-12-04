use ::laravel::config::Section;

/// The `eloquentfilter` configuration section, read from the environment (`config/eloquentfilter.php` in the PHP
/// package).
///
/// Change single fields in `src/app.rs` with `config.section_mut::<EloquentFilterConfig>().paginate_limit = 25`.
#[derive(Debug, Clone, Section)]
pub struct EloquentFilterConfig {
    /// The page size of `paginate_filter` and `simple_paginate_filter` when none is given
    /// (`paginate_limit`; the PHP package reads `PAGINATION_LIMIT_DEFAULT` too).
    #[env("PAGINATION_LIMIT_DEFAULT", default = 15)]
    pub paginate_limit: u64,
    /// The directory the `model:filter` command writes filters to, relative to the application's base path
    /// (the counterpart of `namespace`).
    #[env("ELOQUENTFILTER_PATH", default = "src/model_filters")]
    pub path: String,
    /// The module path of that directory, used in the generated file's docs and as `{{namespace}}` in stubs.
    #[env("ELOQUENTFILTER_NAMESPACE", default = "crate::model_filters")]
    pub namespace: String,
    /// The module path of the models, which the generated filter imports its model from.
    #[env("ELOQUENTFILTER_MODEL_PATH", default = "crate::models")]
    pub model_path: String,
    /// A custom stub for `model:filter`, relative to the base path or absolute (`generator.stub`). Unset uses the
    /// stub of the crate, [`DEFAULT_STUB`](crate::generator::DEFAULT_STUB).
    #[env("ELOQUENTFILTER_STUB")]
    pub stub: Option<String>,
}

impl EloquentFilterConfig {
    /// The page size to use: the configured limit, or 15 when it is `0`.
    #[must_use]
    pub fn limit(&self) -> u64 {
        if self.paginate_limit == 0 {
            15
        } else {
            self.paginate_limit
        }
    }

    /// The section of the running application, or the defaults when
    /// [`ModelFilterServiceProvider`](crate::ModelFilterServiceProvider) is not registered.
    ///
    /// Call it inside the application (a handler, a job, a test with an `Application`).
    #[must_use]
    pub fn current() -> Self {
        ::laravel::config().get::<Self>().cloned().unwrap_or(Self {
            paginate_limit: 15,
            path: "src/model_filters".to_owned(),
            namespace: "crate::model_filters".to_owned(),
            model_path: "crate::models".to_owned(),
            stub: None,
        })
    }
}
