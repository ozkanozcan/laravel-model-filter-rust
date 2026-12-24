# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project follows
[Semantic Versioning](https://semver.org/) (0.x releases may change the API between minor versions).

## [0.1.4] - 2026-12-25

### Changed

- Accept Laravel Rust 0.5 as well as 0.1 to 0.4 (`laravel-rust = ">=0.1, <0.6"`). No code changes; the package builds
  and its tests pass on 0.5.

## [0.1.3] - 2026-12-18

### Changed

- The `laravel` feature now accepts Laravel Rust 0.4 as well as 0.1 to 0.3 (`laravel-rust = ">=0.1, <0.5"`). No
  code changes; the package builds and its tests pass on 0.4.

## [0.1.2] - 2026-12-09

### Changed

- The `laravel` feature now accepts Laravel Rust 0.3 as well as 0.1 and 0.2 (`laravel-rust = ">=0.1, <0.4"`). No
  code changes; the package builds and its tests pass on 0.3.

## [0.1.1] - 2026-12-05

### Changed

- The `laravel` feature now accepts Laravel Rust 0.2 as well as 0.1 (`laravel-rust = ">=0.1, <0.3"`). No code
  changes; the package builds and its tests pass on both lines.

## [0.1.0] - 2026-12-03

### Added

- `ModelFilter<Q>`: maps input keys to filter methods (`company_id` calls `company`, `first_name` calls `firstName`),
  with `drop_id_suffix`, `convert_to_camel_cased_methods`, `allow_empty_filters`, `include_input`, a blacklist
  (`blacklist_method`, `whitelist_method`, `method_is_callable`), a `setup` step that can push input and
  `handle` returning the query and the input that was used.
- Relation filters: `Relation` in the core and `RelationFilter` with `ModelFilter::relation_filter` and
  `ModelFilter::related` for `Builder<M>`. They add one `exists` subquery with input aliases, the filter of the
  related model (`ModelFilter<Conditions>`), `setup` and local constraints.
- `Input`: ordered input with `insert`, `merge`, `get`, JSON and pairs conversions and `to_query_pairs`.
- `Filterable` for models (`filter`, `filter_with`) and `Filtered` with `get`, `first`, `scope`, `paginate_filter`,
  `simple_paginate_filter` and the named-page variants; page links keep the filters.
- `FilterScopes`: `where_like`, `where_begins_with`, `where_ends_with`.
- `EloquentFilterConfig` (`PAGINATION_LIMIT_DEFAULT`, `ELOQUENTFILTER_PATH`, `ELOQUENTFILTER_NAMESPACE`,
  `ELOQUENTFILTER_MODEL_PATH`, `ELOQUENTFILTER_STUB`) and `ModelFilterServiceProvider`.
- The `model:filter` command with `--force` and `--noregister`, a default stub, custom stubs and nested names.
- NOTICE with the `tucker-eric/eloquentfilter` copyright and license text.
