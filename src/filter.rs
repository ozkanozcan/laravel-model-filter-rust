use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use serde_json::Value;

use crate::input::Input;
use crate::naming::filter_method_name;

type Method<Q> = Arc<dyn Fn(Q, &Value, &Input) -> Q + Send + Sync>;
type Setup<Q> = Arc<dyn Fn(Q, &mut Input) -> Q + Send + Sync>;
type Apply<Q> = Arc<dyn Fn(Q, &Input, &Input) -> Q + Send + Sync>;
type Include = Arc<dyn Fn(&str, &Value) -> bool + Send + Sync>;

/// A filter: it maps the keys of an [`Input`] to methods that narrow a query `Q`.
///
/// This is the framework-independent heart of the crate and the counterpart of `EloquentFilter\ModelFilter`. `Q` is
/// the query type, normally `laravel::db::Builder<Model>` (see the `Filterable` trait), but any value that methods
/// can take and return works, which is how the tests run without a database.
///
/// ```
/// use laravel_model_filter::{Input, ModelFilter};
///
/// // The query here is a plain list of conditions.
/// let filter = ModelFilter::<Vec<String>>::new()
///     .method("name", |mut query, value| {
///         query.push(format!("name = {value}"));
///         query
///     })
///     .method("firstName", |mut query, value| {
///         query.push(format!("first_name = {value}"));
///         query
///     });
///
/// let applied = filter.handle(Vec::new(), Input::new().with("name", "Ada").with("first_name", "Grace").with("x", ""));
///
/// assert_eq!(applied.query, ["name = \"Ada\"", "first_name = \"Grace\""]);
/// // Empty input never reaches a method and is not reported as used.
/// assert_eq!(applied.input.len(), 2);
/// ```
///
/// # Method names
///
/// A method is registered under the name an input key maps to ([`ModelFilter::filter_method`]): by default a trailing
/// `_id` is dropped (`company_id` is `company`) and the key is camel cased (`first_name` is `firstName`).
/// [`drop_id_suffix`](Self::drop_id_suffix) and [`convert_to_camel_cased_methods`](Self::convert_to_camel_cased_methods)
/// change that, and a [blacklist](Self::blacklist_method) switches single methods off.
///
/// A filter holds no query and no input, so one filter value can serve many requests and can be shared between
/// threads.
pub struct ModelFilter<Q> {
    methods: HashMap<String, Method<Q>>,
    setup: Option<Setup<Q>>,
    relations: Vec<Relation<Q>>,
    blacklist: Vec<String>,
    allow_empty: bool,
    drop_id: bool,
    camel_cased: bool,
    relations_enabled: bool,
    include: Option<Include>,
}

impl<Q> Clone for ModelFilter<Q> {
    fn clone(&self) -> Self {
        Self {
            methods: self.methods.clone(),
            setup: self.setup.clone(),
            relations: self.relations.clone(),
            blacklist: self.blacklist.clone(),
            allow_empty: self.allow_empty,
            drop_id: self.drop_id,
            camel_cased: self.camel_cased,
            relations_enabled: self.relations_enabled,
            include: self.include.clone(),
        }
    }
}

impl<Q> Default for ModelFilter<Q> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Q> fmt::Debug for ModelFilter<Q> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut methods: Vec<&String> = self.methods.keys().collect();
        methods.sort();

        formatter
            .debug_struct("ModelFilter")
            .field("methods", &methods)
            .field(
                "relations",
                &self.relations.iter().map(|relation| &relation.name).collect::<Vec<_>>(),
            )
            .field("blacklist", &self.blacklist)
            .field("allow_empty", &self.allow_empty)
            .field("drop_id", &self.drop_id)
            .field("camel_cased", &self.camel_cased)
            .field("relations_enabled", &self.relations_enabled)
            .finish_non_exhaustive()
    }
}

/// The result of [`ModelFilter::handle`].
#[derive(Debug, Clone)]
pub struct Applied<Q> {
    /// The filtered query.
    pub query: Q,
    /// The input that was used: the input without the values the filter treats as empty. Paginators append it to
    /// their page links (`$this->filtered` in the PHP package). Values a `setup` function pushed are not part of it.
    pub input: Input,
}

impl<Q> ModelFilter<Q> {
    /// A filter with no methods: drop `_id`, camel cased method names, empty input removed, relations enabled.
    #[must_use]
    pub fn new() -> Self {
        Self {
            methods: HashMap::new(),
            setup: None,
            relations: Vec::new(),
            blacklist: Vec::new(),
            allow_empty: false,
            drop_id: true,
            camel_cased: true,
            relations_enabled: true,
            include: None,
        }
    }

    /// Register the method for an input key: `|query, value| query`.
    ///
    /// `name` is the method name the key maps to, see [`filter_method`](Self::filter_method). Registering a name
    /// again replaces the earlier method.
    #[must_use]
    pub fn method<F>(self, name: impl Into<String>, method: F) -> Self
    where
        F: Fn(Q, &Value) -> Q + Send + Sync + 'static,
    {
        self.method_with(name, move |query, value, _| method(query, value))
    }

    /// Like [`method`](Self::method), and the method also gets the whole input, for a filter that depends on a
    /// second value (`$this->input('other')` in the PHP package).
    #[must_use]
    pub fn method_with<F>(mut self, name: impl Into<String>, method: F) -> Self
    where
        F: Fn(Q, &Value, &Input) -> Q + Send + Sync + 'static,
    {
        self.methods.insert(name.into(), Arc::new(method));
        self
    }

    /// Run `setup` before any input method: global constraints (`setup()` in the PHP package).
    ///
    /// It gets the input mutably, so it can add values with [`Input::insert`] and [`Input::merge`], which then run
    /// their methods and relation filters (`push()` in the PHP package).
    #[must_use]
    pub fn setup<F>(mut self, setup: F) -> Self
    where
        F: Fn(Q, &mut Input) -> Q + Send + Sync + 'static,
    {
        self.setup = Some(Arc::new(setup));
        self
    }

    /// Add a relation filter, see [`Relation`]. A relation with the same name is replaced.
    #[must_use]
    pub fn relation(mut self, relation: Relation<Q>) -> Self {
        self.relations.retain(|existing| existing.name != relation.name);
        self.relations.push(relation);
        self
    }

    /// Never call this method, even when its input key is present (`blacklistMethod`).
    #[must_use]
    pub fn blacklist_method(mut self, method: impl Into<String>) -> Self {
        let method = method.into();

        if !self.blacklist.contains(&method) {
            self.blacklist.push(method);
        }

        self
    }

    /// Remove a method from the blacklist (`whitelistMethod`).
    #[must_use]
    pub fn whitelist_method(mut self, method: &str) -> Self {
        self.blacklist.retain(|name| name != method);
        self
    }

    /// Whether the method is blacklisted (`methodIsBlacklisted`).
    #[must_use]
    pub fn method_is_blacklisted(&self, method: &str) -> bool {
        self.blacklist.iter().any(|name| name == method)
    }

    /// Whether the method is registered and not blacklisted (`methodIsCallable`).
    #[must_use]
    pub fn method_is_callable(&self, method: &str) -> bool {
        !self.method_is_blacklisted(method) && self.methods.contains_key(method)
    }

    /// Drop `_id` from the end of input keys when looking for methods (default `true`, `dropIdSuffix`).
    #[must_use]
    pub fn drop_id_suffix(mut self, drop: bool) -> Self {
        self.drop_id = drop;
        self
    }

    /// Whether `_id` is dropped from input keys.
    #[must_use]
    pub fn drops_id_suffix(&self) -> bool {
        self.drop_id
    }

    /// Convert input keys to camelCase when looking for methods (default `true`, `convertToCamelCasedMethods`).
    #[must_use]
    pub fn convert_to_camel_cased_methods(mut self, convert: bool) -> Self {
        self.camel_cased = convert;
        self
    }

    /// Whether input keys are converted to camelCase.
    #[must_use]
    pub fn converts_to_camel_cased_methods(&self) -> bool {
        self.camel_cased
    }

    /// Call methods with empty values too: `""`, `null` and empty lists (`$allowedEmptyFilters`, default `false`).
    #[must_use]
    pub fn allow_empty_filters(mut self, allow: bool) -> Self {
        self.allow_empty = allow;
        self
    }

    /// Decide per key and value whether it is filter input (`includeFilterInput`). The default rejects `""`, `null`
    /// and empty lists.
    #[must_use]
    pub fn include_input<F>(mut self, include: F) -> Self
    where
        F: Fn(&str, &Value) -> bool + Send + Sync + 'static,
    {
        self.include = Some(Arc::new(include));
        self
    }

    /// Filter by relations (default `true`). Turn it off for a query whose related table is joined, so no
    /// `exists` subquery is added (`disableRelations` and `enableRelations`).
    #[must_use]
    pub fn relations_enabled(mut self, enabled: bool) -> Self {
        self.relations_enabled = enabled;
        self
    }

    /// Whether relation filters run (`relationsEnabled`).
    #[must_use]
    pub fn are_relations_enabled(&self) -> bool {
        self.relations_enabled
    }

    /// The method name an input key maps to, with this filter's settings (`getFilterMethod`).
    #[must_use]
    pub fn filter_method(&self, key: &str) -> String {
        filter_method_name(key, self.drop_id, self.camel_cased)
    }

    /// Whether `key => value` is input the filter works with (`includeFilterInput`).
    #[must_use]
    pub fn includes(&self, key: &str, value: &Value) -> bool {
        match &self.include {
            Some(include) => include(key, value),
            None => default_include(value),
        }
    }

    /// Remove the values that are not filter input (`removeEmptyInput`). With
    /// [`allow_empty_filters`](Self::allow_empty_filters) the input is returned as it is.
    #[must_use]
    pub fn remove_empty_input(&self, input: Input) -> Input {
        if self.allow_empty {
            input
        } else {
            input.retain(|key, value| self.includes(key, value))
        }
    }

    /// The relations of this filter, in the order they were added (`getAllRelations`).
    pub fn relations(&self) -> impl Iterator<Item = &Relation<Q>> {
        self.relations.iter()
    }

    /// The input that goes to the filter of a relation: the relation's keys that are present and not empty, under
    /// their output names (`getRelatedFilterInput`). An unknown relation gives an empty input.
    #[must_use]
    pub fn related_filter_input(&self, relation: &str, input: &Input) -> Input {
        self.relations
            .iter()
            .find(|candidate| candidate.name == relation)
            .map(|candidate| candidate.filter_input(input, |key, value| self.includes(key, value)))
            .unwrap_or_default()
    }

    /// Whether the relation has input to filter by or local constraints (`relationIsFilterable`).
    #[must_use]
    pub fn relation_is_filterable(&self, relation: &str, input: &Input) -> bool {
        self.relation_uses_filter(relation, input) || self.relation_is_local(relation)
    }

    /// Whether there is input for the relation's own filter (`relationUsesFilter`).
    #[must_use]
    pub fn relation_uses_filter(&self, relation: &str, input: &Input) -> bool {
        !self.related_filter_input(relation, input).is_empty()
    }

    /// Whether the relation has local constraints that apply without input (`relationIsLocal`).
    #[must_use]
    pub fn relation_is_local(&self, relation: &str) -> bool {
        self.relations
            .iter()
            .any(|candidate| candidate.name == relation && candidate.always)
    }

    /// Apply the filter to `query` (`handle`): empty input is removed, `setup` runs, every input key with a callable
    /// method runs it, then the relation filters run.
    #[must_use]
    pub fn handle(&self, query: Q, input: Input) -> Applied<Q> {
        let filtered = self.remove_empty_input(input);
        let mut input = filtered.clone();
        let mut query = query;

        if let Some(setup) = &self.setup {
            query = setup(query, &mut input);
        }

        query = self.filter_input(query, &input);

        if self.relations_enabled {
            query = self.filter_relations(query, &input);
        }

        Applied { query, input: filtered }
    }

    /// Run the input methods only (`filterInput`).
    #[must_use]
    pub fn filter_input(&self, mut query: Q, input: &Input) -> Q {
        for (key, value) in input.iter() {
            let name = self.filter_method(key);

            if self.method_is_blacklisted(&name) {
                continue;
            }

            if let Some(method) = self.methods.get(&name) {
                query = method(query, value, input);
            }
        }

        query
    }

    /// Run the relation filters only (`filterRelations`), whether or not relations are enabled.
    #[must_use]
    pub fn filter_relations(&self, mut query: Q, input: &Input) -> Q {
        for relation in &self.relations {
            let related = relation.filter_input(input, |key, value| self.includes(key, value));

            if !related.is_empty() || relation.always {
                query = (relation.apply)(query, &related, input);
            }
        }

        query
    }
}

fn default_include(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Bool(_) | Value::Number(_) | Value::Object(_) => true,
    }
}

/// A relation filter of a [`ModelFilter`]: which input keys belong to a related model and what to do with them.
///
/// It is the counterpart of one `$relations` entry. `name` identifies the relation, `keys` choose the input that
/// goes to the related model, and `apply` narrows the query with it. The `Filterable` integration builds these for
/// `exists` subqueries; with a plain query type you write `apply` yourself:
///
/// ```
/// use laravel_model_filter::{Input, ModelFilter, Relation};
///
/// // `client_name` is filtered on the `clients` relation as `name`.
/// let filter = ModelFilter::<Vec<String>>::new().relation(
///     Relation::new("clients", |mut query: Vec<String>, related, _input| {
///         query.push(format!("clients where {:?}", related.iter().collect::<Vec<_>>()));
///         query
///     })
///     .key("client_name", "name"),
/// );
///
/// let applied = filter.handle(Vec::new(), Input::new().with("client_name", "Acme"));
///
/// assert_eq!(applied.query.len(), 1);
/// ```
pub struct Relation<Q> {
    name: String,
    keys: Vec<(String, String)>,
    always: bool,
    apply: Apply<Q>,
}

impl<Q> Clone for Relation<Q> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            keys: self.keys.clone(),
            always: self.always,
            apply: self.apply.clone(),
        }
    }
}

impl<Q> fmt::Debug for Relation<Q> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Relation")
            .field("name", &self.name)
            .field("keys", &self.keys)
            .field("always", &self.always)
            .finish_non_exhaustive()
    }
}

impl<Q> Relation<Q> {
    /// A relation named `name`. `apply` gets the query, the input of this relation (its keys under their output
    /// names) and the whole input.
    #[must_use]
    pub fn new<F>(name: impl Into<String>, apply: F) -> Self
    where
        F: Fn(Q, &Input, &Input) -> Q + Send + Sync + 'static,
    {
        Self {
            name: name.into(),
            keys: Vec::new(),
            always: false,
            apply: Arc::new(apply),
        }
    }

    /// Send the input key `input_key` to the related filter as `name`: the alias support of the PHP package
    /// (`['client_name' => 'name']`).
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

    /// Apply the relation even when none of its keys is in the input, because it has local constraints.
    #[must_use]
    pub fn always(mut self) -> Self {
        self.always = true;
        self
    }

    /// The relation's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    fn filter_input(&self, input: &Input, includes: impl Fn(&str, &Value) -> bool) -> Input {
        let mut output = Input::new();

        for (key, name) in &self.keys {
            if let Some(value) = input.get(key)
                && includes(key, value)
            {
                output.insert(name.clone(), value.clone());
            }
        }

        output
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    type Log = Vec<String>;

    fn record(name: &'static str) -> impl Fn(Log, &Value) -> Log + Send + Sync + 'static {
        move |mut log, value| {
            log.push(format!("{name}={value}"));
            log
        }
    }

    fn filter() -> ModelFilter<Log> {
        ModelFilter::<Log>::new()
            .method("name", record("name"))
            .method("company", record("company"))
            .method("firstName", record("firstName"))
            .method("first_name", record("first_name"))
    }

    #[test]
    fn keys_map_to_methods_in_input_order() {
        let input = Input::new()
            .with("company_id", 7)
            .with("name", "Ada")
            .with("first_name", "G");
        let applied = filter().handle(Vec::new(), input);

        assert_eq!(applied.query, ["company=7", "name=\"Ada\"", "firstName=\"G\""]);
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let applied = filter().handle(Vec::new(), Input::new().with("nothing", 1).with("name", "x"));

        assert_eq!(applied.query, ["name=\"x\""]);
    }

    #[test]
    fn id_suffix_and_camel_case_can_be_switched_off() {
        let keep_id = ModelFilter::<Log>::new()
            .method("company_id", record("company_id"))
            .drop_id_suffix(false)
            .convert_to_camel_cased_methods(false);

        assert!(!keep_id.drops_id_suffix());
        assert!(!keep_id.converts_to_camel_cased_methods());
        assert_eq!(keep_id.filter_method("company_id"), "company_id");

        let applied = keep_id.handle(Vec::new(), Input::new().with("company_id", 1));

        assert_eq!(applied.query, ["company_id=1"]);
    }

    #[test]
    fn empty_input_is_removed_unless_allowed() {
        let input = Input::new()
            .with("name", "")
            .with("company_id", Value::Null)
            .with("first_name", json!([]))
            .with("zero", 0)
            .with("flag", false);
        let strict = filter();

        assert!(strict.handle(Vec::new(), input.clone()).query.is_empty());
        assert_eq!(strict.remove_empty_input(input.clone()).len(), 2);

        let lenient = filter().allow_empty_filters(true);
        let applied = lenient.handle(Vec::new(), input);

        assert_eq!(applied.query, ["name=\"\"", "company=null", "firstName=[]"]);
    }

    #[test]
    fn a_custom_include_rule_replaces_the_default() {
        let filter = filter().include_input(|_, value| value != &json!("skip"));
        let applied = filter.handle(Vec::new(), Input::new().with("name", "skip").with("company_id", 2));

        assert_eq!(applied.query, ["company=2"]);
    }

    #[test]
    fn the_blacklist_stops_a_method_and_the_whitelist_restores_it() {
        let blocked = filter().blacklist_method("name");

        assert!(blocked.method_is_blacklisted("name"));
        assert!(!blocked.method_is_callable("name"));
        assert!(
            blocked
                .handle(Vec::new(), Input::new().with("name", "x"))
                .query
                .is_empty()
        );

        let restored = blocked.whitelist_method("name");

        assert!(restored.method_is_callable("name"));
        assert!(!restored.method_is_callable("missing"));
        assert_eq!(
            restored.handle(Vec::new(), Input::new().with("name", "x")).query.len(),
            1
        );
    }

    #[test]
    fn setup_runs_first_and_can_push_input() {
        let filter = filter().setup(|mut log: Log, input| {
            log.push("setup".to_owned());
            input.insert("company_id", 9);
            log
        });
        let applied = filter.handle(Vec::new(), Input::new().with("name", "x"));

        assert_eq!(applied.query, ["setup", "name=\"x\"", "company=9"]);
        // Pushed values are not part of the input that was used.
        assert_eq!(applied.input.len(), 1);
    }

    #[test]
    fn a_method_can_read_other_input() {
        let filter = ModelFilter::<Log>::new().method_with("min", |mut log, value, input| {
            log.push(format!("min={value} max={}", input.get_or("max", &Value::Null)));
            log
        });
        let applied = filter.handle(Vec::new(), Input::new().with("min", 1).with("max", 5));

        assert_eq!(applied.query, ["min=1 max=5"]);
    }

    fn with_relation() -> ModelFilter<Log> {
        ModelFilter::<Log>::new()
            .method("name", record("name"))
            .relation(
                Relation::new("clients", |mut log: Log, related, _| {
                    log.push(format!(
                        "clients:{}",
                        serde_json::to_string(related).unwrap_or_default()
                    ));
                    log
                })
                .key("client_name", "name")
                .keys(["email"]),
            )
            .relation(
                Relation::new("tags", |mut log: Log, related, _| {
                    log.push(format!("tags:{}", related.len()));
                    log
                })
                .always(),
            )
    }

    #[test]
    fn relation_input_is_aliased_and_empty_values_are_left_out() {
        let filter = with_relation();
        let input = Input::new()
            .with("client_name", "Acme")
            .with("email", "")
            .with("other", 1);

        assert_eq!(filter.related_filter_input("clients", &input).len(), 1);
        assert!(filter.relation_uses_filter("clients", &input));
        assert!(filter.relation_is_filterable("clients", &input));
        assert!(!filter.relation_is_local("clients"));
        assert!(filter.relation_is_local("tags"));
        assert!(filter.related_filter_input("missing", &input).is_empty());

        let applied = filter.handle(Vec::new(), input);

        assert_eq!(applied.query, ["clients:{\"name\":\"Acme\"}", "tags:0"]);
    }

    #[test]
    fn a_relation_without_input_or_local_constraints_does_not_run() {
        let applied = with_relation().handle(Vec::new(), Input::new().with("name", "x"));

        assert_eq!(applied.query, ["name=\"x\"", "tags:0"]);
    }

    #[test]
    fn disabled_relations_do_not_run() {
        let filter = with_relation().relations_enabled(false);

        assert!(!filter.are_relations_enabled());
        assert!(
            filter
                .handle(Vec::new(), Input::new().with("client_name", "Acme"))
                .query
                .is_empty()
        );
        // The relation step can still be called directly.
        assert_eq!(
            filter
                .filter_relations(Vec::new(), &Input::new().with("client_name", "Acme"))
                .len(),
            2
        );
    }

    #[test]
    fn a_relation_with_the_same_name_is_replaced() {
        let filter = with_relation().relation(Relation::new("clients", |log: Log, _, _| log).always());

        assert_eq!(filter.relations().count(), 2);
    }

    #[test]
    fn filters_are_cloneable_and_shareable() {
        fn assert_send_sync<T: Send + Sync>(_: &T) {}

        let filter = with_relation();

        assert_send_sync(&filter);
        assert_eq!(filter.clone().relations().count(), 2);
        assert!(format!("{filter:?}").contains("clients"));
    }
}
