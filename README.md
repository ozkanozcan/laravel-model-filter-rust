# laravel-model-filter

> Part of **OzSuite**, open-source packages for Laravel Rust by Özkan Özcan. A community package, not an official Laravel package. See [all OzSuite packages](https://github.com/ozkanozcan/laravel-rust-packages).

Laravel Rust counterpart of [tucker-eric/eloquentfilter](https://github.com/Tucker-Eric/EloquentFilter) (created by
Eric Tucker, MIT licensed): map the keys of a request's query string to filter methods on a model, filter by relations,
paginate with the filters kept in the page links, and generate filter files with `model:filter`.

> **Beta notice.** Laravel Rust (`laravel-rust` 0.1.x and 0.2.x) is in beta and its API may change before 1.0. All framework code
> lives in the `integration` module behind the `laravel` feature, so a framework change only touches that layer. The
> filter engine (`ModelFilter`, `Input`, `Relation`) does not depend on the framework.

## Installation

```shell
cargo add laravel-model-filter
```

Only the filter engine, without Laravel Rust:

```shell
cargo add laravel-model-filter --no-default-features
```

Register the provider in `src/app.rs`. It is optional: it adds the config section and the `model:filter` command.

```rust
Application::configure().with_providers(|providers| {
    providers.add(laravel_model_filter::ModelFilterServiceProvider);
})
```

## Usage

PHP resolves the filter class of a model by naming convention. Rust has no reflection, so a model says which filter
it uses. A filter registers one method per input key. `company_id` calls the method `company` (`_id` is dropped) and
`first_name` calls `firstName` (camel case), exactly like the PHP package.

```rust
use laravel::db::Builder;
use laravel_model_filter::{Filterable, ModelFilter};

impl Filterable for User {
    fn filter_query() -> Builder<Self> {
        User::query()
    }

    fn model_filter() -> ModelFilter<Builder<Self>> {
        ModelFilter::<Builder<Self>>::new()
            // ?name=ada
            .method("name", |query, value| query.filter(User::name.contains(value.as_str().unwrap_or_default())))
            // ?company_id=7
            .method("company", |query, value| query.filter(User::company_id.eq(value.as_i64().unwrap_or_default())))
            // Never call this one, even when ?secret=1 is sent.
            .blacklist_method("secret")
    }
}

// Anywhere with the request's query string as JSON or pairs:
let users = User::filter(input).get().await?;
let page = User::filter(input).paginate_filter(None).await?;
```

`User::filter(input)` returns `Filtered`, which holds the query and the input that was used. Empty values (`""`,
`null`, `[]`) are removed before any method runs and are not in the page links. `.query()`, `.into_query()` and
`.scope(|query| ..)` give you the `Builder` to add more clauses, for example an order.

`input` can be `serde_json::json!({ .. })`, `Input::new().with("name", "ada")` or `Input::from([("name", "ada")])`.

### Setup, blacklist and options

```rust
ModelFilter::<Builder<User>>::new()
    // Runs before the input methods. It may add input, like `push()` in PHP.
    .setup(|query, input| {
        input.insert("active", true);
        query.filter(User::deleted_at.is_null())
    })
    .blacklist_method("secret")          // blacklistMethod / whitelistMethod
    .drop_id_suffix(false)               // dropIdSuffix: `company_id` stays `companyId`
    .convert_to_camel_cased_methods(false) // convertToCamelCasedMethods: `first_name` stays `first_name`
    .allow_empty_filters(true)           // $allowedEmptyFilters
    .include_input(|key, value| !value.is_null()) // includeFilterInput
```

A method that needs a second value uses `method_with(name, |query, value, input| ..)`.

### Filtering by relations

A relation filter adds an `exists` subquery (`whereHas`). The filter of the related model works on `Conditions`,
conditions on the related model's columns, because the subquery cannot run as its own query.

```rust
let post_filter = ModelFilter::<Conditions>::new()
    .method("title", |conditions, value| conditions.and(Post::title.contains(value.as_str().unwrap_or_default())))
    .method("votes", |conditions, value| conditions.and(Post::votes.ge(value.as_i64().unwrap_or_default())));

ModelFilter::<Builder<User>>::new().relation_filter(
    "posts",
    User::posts,
    RelationFilter::new()
        .key("post_title", "title")   // the alias form: ['post_title' => 'title']
        .keys(["votes"])
        .filter(post_filter)
        .setup(|conditions| conditions.and(Post::published.eq(true)))   // {relation}Setup
        .related(Post::votes.gt(0)),                                    // related('posts', ..)
)
```

All keys of one relation filter land on the same related row. `ModelFilter::related(name, relation, condition)` is the
short form for a constraint that needs no input. Nested relations (`clients.locations` in PHP) are written as
conditions on the relation: `Post::comments.exists()` inside a `Conditions` method. `relations_enabled(false)` turns
relation filters off (`disableRelations`).

### Pagination

```rust
let page = User::filter(input).paginate_filter(None).await?;          // LengthAwarePaginator
let page = User::filter(input).simple_paginate_filter(20).await?;     // simplePaginateFilter
let page = User::filter(input).paginate_filter_named(20, "p", None).await?;
```

`None` (or `0`) uses `paginate_limit` from the config section (15 by default). The page links keep the filters:
`?company_id=7&page=2`, lists as `tags[0]=a`, like PHP's `http_build_query`.

### Dynamic filters and LIKE scopes

```rust
User::filter_with(input, admin_filter())          // another filter for this call

use laravel_model_filter::FilterScopes as _;
User::query().where_like("name", "ada")           // whereLike / whereBeginsWith / whereEndsWith
```

Unlike the PHP scopes, the value is escaped: `%` and `_` in it match only themselves.

### Generating a filter

```shell
laravel model:filter User            # src/model_filters/user_filter.rs, adds `pub mod user_filter;`
laravel model:filter Admin/User      # src/model_filters/admin/user_filter.rs
laravel model:filter User --force    # overwrite
```

The stub has the placeholders `{{class}}`, `{{function}}`, `{{model}}`, `{{model_path}}` and `{{namespace}}`.

## Configuration

Read from the environment (PHP keeps these in `config/eloquentfilter.php`). Change single fields in `src/app.rs` with
`config.section_mut::<EloquentFilterConfig>()`.

| Variable | Default | Meaning |
| --- | --- | --- |
| `PAGINATION_LIMIT_DEFAULT` | `15` | Page size of `paginate_filter` and `simple_paginate_filter` (`paginate_limit`). |
| `ELOQUENTFILTER_PATH` | `src/model_filters` | Where `model:filter` writes, relative to the base path (PHP `namespace`). |
| `ELOQUENTFILTER_NAMESPACE` | `crate::model_filters` | Module path of that directory, for stubs. |
| `ELOQUENTFILTER_MODEL_PATH` | `crate::models` | Module path of the models, imported by the generated filter. |
| `ELOQUENTFILTER_STUB` | built in | A custom stub (PHP `generator.stub`). |

## Plain Rust

`ModelFilter<Q>` works on any query type `Q`, so the core runs without a database:

```rust
use laravel_model_filter::{Input, ModelFilter};

let filter = ModelFilter::<Vec<String>>::new().method("company", |mut query, value| {
    query.push(format!("company_id = {value}"));
    query
});
let applied = filter.handle(Vec::new(), Input::new().with("company_id", 7).with("name", ""));

assert_eq!(applied.query, ["company_id = 7"]);
```

## Coverage of tucker-eric/eloquentfilter

| PHP feature | Rust | Status |
| --- | --- | --- |
| Input key to method (`drop_id`, `camel_cased_methods`, `getFilterMethod`) | `ModelFilter::method`, `filter_method` | done |
| Empty input removal, `allowedEmptyFilters`, `includeFilterInput` | `allow_empty_filters`, `include_input` | done |
| `setup()`, `push()`, `input()` | `setup`, `Input::insert/merge/get` | done |
| Blacklist | `blacklist_method`, `whitelist_method`, `method_is_callable` | done |
| `filter()` scope, `provideFilter`/`modelFilter` | `Filterable::filter`, `model_filter` | done (explicit, no class-name guessing) |
| Dynamic filters (`filter($input, Other::class)`) | `Filterable::filter_with` | done |
| `$relations` array with aliases | `RelationFilter::key/keys/filter` | done |
| `related()` and `addRelated()` | `RelationFilter::related/add_related`, `ModelFilter::related` | done, one definition per relation name |
| `{relation}Setup()` | `RelationFilter::setup` | done |
| `disableRelations`/`enableRelations` | `relations_enabled` | done |
| Relation introspection (`getAllRelations`, `relationIsFilterable` ...) | `related_filter_input`, `relation_is_*` | done |
| Nested relation names (`clients.locations`) | compose conditions by hand | partial |
| Joined tables (`relationIsJoined`, `filterJoinedRelation`) | - | not applicable (typed `exists` filters; no join introspection) |
| `__call` forwarding to the query builder | closures get the query | not applicable |
| `paginateFilter`, `simplePaginateFilter` | `Filtered::paginate_filter`, `simple_paginate_filter` | done |
| Pagination macros on relations (`Relation::paginateFilter`) | - | not applicable |
| `whereLike`, `whereBeginsWith`, `whereEndsWith` | `FilterScopes` | done |
| Config: `namespace`, `paginate_limit`, `generator.stub` | `EloquentFilterConfig` | done (`namespace` is a directory) |
| Service provider, `model:filter` command | `ModelFilterServiceProvider`, `MakeModelFilter` | done |
| Config publishing, Lumen provider | - | not applicable |

Estimated coverage: about 85 percent of the PHP package's features, 100 percent of what applies to Rust.

## Feature flags

| Feature | Default | Meaning |
| --- | --- | --- |
| `laravel` | on | The integration: models, relation filters, pagination, config, provider, command. Needs a database backend. |
| `sqlite` | on | SQLite backend on `laravel-rust`. |
| `postgres` | off | PostgreSQL backend: `default-features = false, features = ["laravel", "postgres"]`. |
| `mysql` | off | MySQL backend. |

## Testing

```shell
cargo test
cargo test --no-default-features
```

The core is covered by unit tests; the integration runs against the framework's in-memory SQLite. No external service
is used.

## OzSuite packages

OzSuite is a family of open-source packages for Laravel Rust, maintained by Özkan Özcan. The full, up-to-date list lives at [ozkanozcan/laravel-rust-packages](https://github.com/ozkanozcan/laravel-rust-packages).

## Support and custom work

This package is built and maintained by [Özkan Özcan](https://ozkanozcan.com). See it running in the
[live demo](https://rustdemo.ozkanozcan.com).

Need a fix sooner, a custom feature, a port of another Laravel package, or a project moved to Laravel Rust?
[Hire me](https://ozkanozcan.com/laravel-rust/?utm_source=github&utm_medium=readme&utm_campaign=laravel-model-filter-rust): I reply within one working day.

## License

MIT. See [LICENSE](LICENSE). The API mirrors `tucker-eric/eloquentfilter` (MIT, Copyright (c) Eric Tucker); its notice is in
[NOTICE](NOTICE).
