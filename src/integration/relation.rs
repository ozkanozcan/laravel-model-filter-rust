use std::sync::Arc;

use ::laravel::db::{Builder, Condition, IntoCondition, all};
use ::laravel::model::{IntoHas, Model};

use crate::filter::{ModelFilter, Relation};
use crate::input::Input;

/// The conditions a filter of a related model collects.
///
/// A relation filter cannot work on a `Builder` of the related model: it becomes the `exists` subquery of the
/// parent query. So the filter of a related model works on `Conditions`, a list of conditions on the related model's
/// columns that are joined with `and`, and `RelatedFilter = ModelFilter<Conditions>`.
///
/// ```ignore
/// let posts: ModelFilter<Conditions> = ModelFilter::new()
///     .method("title", |conditions, value| conditions.and(Post::title.contains(value.as_str().unwrap_or_default())));
/// ```
#[derive(Clone, Debug, Default)]
pub struct Conditions(Vec<Condition>);

impl Conditions {
    /// No conditions.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a condition. `None` adds nothing.
    #[must_use]
    pub fn and(mut self, condition: impl IntoCondition) -> Self {
        self.0.extend(condition.into_condition());
        self
    }

    /// Whether no condition was added.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The conditions joined with `and`, or `None` when there are none.
    #[must_use]
    pub fn into_condition(self) -> Option<Condition> {
        if self.0.is_empty() { None } else { Some(all(self.0)) }
    }
}

type Local = Arc<dyn Fn(&Input) -> Option<Condition> + Send + Sync>;
type Setup = Arc<dyn Fn(Conditions) -> Conditions + Send + Sync>;

/// How one relation of a model is filtered: which input keys it takes, the filter of the related model and the local
/// constraints. Pass it to [`ModelFilter::relation`](crate::ModelFilter) for `Builder<M>`.
///
/// It combines `$relations`, `related()` and `{relation}Setup()` of the PHP package. Everything ends up in one
/// `exists` subquery on the relation:
///
/// ```ignore
/// ModelFilter::<Builder<User>>::new().relation(
///     "posts",
///     User::posts,
///     RelationFilter::new()
///         // `post_title` in the input is `title` for the filter of `Post`.
///         .key("post_title", "title")
///         .filter(post_filter())
///         // Local constraints, `setup` first.
///         .setup(|conditions| conditions.and(Post::published.eq(true)))
///         .related(Post::votes.gt(10)),
/// )
/// ```
#[derive(Clone, Default)]
pub struct RelationFilter {
    keys: Vec<(String, String)>,
    filter: Option<ModelFilter<Conditions>>,
    locals: Vec<Local>,
    setup: Option<Setup>,
}

impl RelationFilter {
    /// A relation filter with no keys, no related filter and no local constraints.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Send the input key `input_key` to the related filter as `name` (the `['client_name' => 'name']` alias form).
    #[must_use]
    pub fn key(mut self, input_key: impl Into<String>, name: impl Into<String>) -> Self {
        self.keys.push((input_key.into(), name.into()));
        self
    }

    /// Send these input keys to the related filter under their own names.
    #[must_use]
    pub fn keys<I, S>(mut self, keys: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for key in keys {
            let key = key.into();
            self.keys.push((key.clone(), key));
        }

        self
    }

    /// The filter of the related model, which gets the relation's input.
    #[must_use]
    pub fn filter(mut self, filter: ModelFilter<Conditions>) -> Self {
        self.filter = Some(filter);
        self
    }

    /// A constraint on the related model that always applies (`related('posts', 'votes', '>', 10)`).
    #[must_use]
    pub fn related(self, condition: Condition) -> Self {
        self.add_related(move |_| Some(condition.clone()))
    }

    /// A constraint built from the whole input (`addRelated` with a closure). Return `None` to add nothing.
    #[must_use]
    pub fn add_related<F>(mut self, local: F) -> Self
    where
        F: Fn(&Input) -> Option<Condition> + Send + Sync + 'static,
    {
        self.locals.push(Arc::new(local));
        self
    }

    /// Constraints that run before the others, whether or not there is input (`{relation}Setup`).
    #[must_use]
    pub fn setup<F>(mut self, setup: F) -> Self
    where
        F: Fn(Conditions) -> Conditions + Send + Sync + 'static,
    {
        self.setup = Some(Arc::new(setup));
        self
    }
}

impl std::fmt::Debug for RelationFilter {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RelationFilter")
            .field("keys", &self.keys)
            .field("filter", &self.filter)
            .field("locals", &self.locals.len())
            .field("setup", &self.setup.is_some())
            .finish()
    }
}

impl<M: Model> ModelFilter<Builder<M>> {
    /// Filter by a relation of the model with an `exists` subquery (`whereHas`). `name` is the relation's name for
    /// [`related_filter_input`](Self::related_filter_input) and the other relation queries; `relation` is the
    /// relation method, such as `User::posts`. A relation with the same name is replaced.
    ///
    /// The subquery is added when one of the spec's input keys is present and not empty, or when the spec has a
    /// `setup` or local constraints (those apply without input, like `$this->related()` in the PHP package).
    #[must_use]
    pub fn relation_filter<R>(self, name: impl Into<String>, relation: R, spec: RelationFilter) -> Self
    where
        R: IntoHas<M, Related: Model> + Copy + Send + Sync + 'static,
    {
        let always = spec.setup.is_some() || !spec.locals.is_empty();
        let keys = spec.keys.clone();
        let mut core = Relation::new(name, move |query: Builder<M>, related: &Input, input: &Input| {
            let mut conditions = Conditions::new();

            if let Some(setup) = &spec.setup {
                conditions = setup(conditions);
            }

            for local in &spec.locals {
                conditions = conditions.and(local(input));
            }

            if !related.is_empty()
                && let Some(filter) = &spec.filter
            {
                conditions = filter.handle(conditions, related.clone()).query;
            }

            query.has_where(relation, conditions.into_condition())
        });

        for (input_key, output) in keys {
            core = core.key(input_key, output);
        }

        if always {
            core = core.always();
        }

        self.relation(core)
    }

    /// Add a constraint on a relation that always applies (`related($relation, $column, $value)`): the models must
    /// have a related row that meets `condition`. A relation with the same name is replaced, use
    /// [`relation_filter`](Self::relation_filter) to combine it with input keys.
    #[must_use]
    pub fn related<R>(self, name: impl Into<String>, relation: R, condition: Condition) -> Self
    where
        R: IntoHas<M, Related: Model> + Copy + Send + Sync + 'static,
    {
        self.relation_filter(name, relation, RelationFilter::new().related(condition))
    }
}
