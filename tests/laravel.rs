//! The Laravel Rust integration against the framework's in-memory SQLite: filters on models, relation filters,
//! pagination that keeps the filters, the config section and the `model:filter` command.
#![cfg(feature = "laravel")]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::config::database::ConnectionConfig;
use laravel::db::{self, Builder};
use laravel::foundation::ApplicationBuilder;
use laravel::model::{HasMany, create, model};
use laravel::testing::prelude::*;
use laravel_model_filter::{
    Conditions, EloquentFilterConfig, FilterScopes as _, Filterable, Input, ModelFilter, ModelFilterServiceProvider,
    RelationFilter,
};
use serde_json::{Value, json};

#[model]
pub struct Author {
    pub id: i64,
    pub name: String,
    pub company_id: i64,
    pub age: i64,
    #[has_many]
    pub posts: HasMany<Post>,
}

#[model]
pub struct Post {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    pub votes: i64,
}

fn text(value: &Value) -> String {
    value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string())
}

fn number(value: &Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        .unwrap_or_default()
}

fn post_filter() -> ModelFilter<Conditions> {
    ModelFilter::<Conditions>::new()
        .method("title", |conditions, value| {
            conditions.and(Post::title.contains(text(value)))
        })
        .method("votes", |conditions, value| {
            conditions.and(Post::votes.ge(number(value)))
        })
}

impl Filterable for Author {
    fn filter_query() -> Builder<Self> {
        Author::query()
    }

    fn model_filter() -> ModelFilter<Builder<Self>> {
        ModelFilter::<Builder<Self>>::new()
            .method("name", |query, value| query.filter(Author::name.contains(text(value))))
            .method("company", |query, value| {
                query.filter(Author::company_id.eq(number(value)))
            })
            .method("minAge", |query, value| query.filter(Author::age.ge(number(value))))
            .method("secret", |query, _| query.filter(Author::id.eq(-1)))
            .blacklist_method("secret")
            .relation_filter(
                "posts",
                Author::posts,
                RelationFilter::new()
                    .key("post_title", "title")
                    .keys(["votes"])
                    .filter(post_filter()),
            )
    }
}

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(ModelFilterServiceProvider);
        })
        .with_config(|config, _| {
            let mut connection = ConnectionConfig::new("sqlite::memory:");
            connection.max_connections = 1;
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
}

async fn create_tables() -> laravel::Result<()> {
    let connection = db::default_connection()?;

    connection
        .schema()
        .create("authors", |table| {
            table.id();
            table.string("name");
            table.big_integer("company_id");
            table.big_integer("age");
        })
        .await?;
    connection
        .schema()
        .create("posts", |table| {
            table.id();
            table.big_integer("author_id");
            table.string("title");
            table.big_integer("votes");
        })
        .await?;

    Ok(())
}

async fn seed() -> laravel::Result<()> {
    create_tables().await?;

    let ada = create!(Author {
        name: "Ada Lovelace",
        company_id: 1,
        age: 36
    })
    .await?;
    let grace = create!(Author {
        name: "Grace Hopper",
        company_id: 1,
        age: 85
    })
    .await?;
    let _linus = create!(Author {
        name: "Linus Torvalds",
        company_id: 2,
        age: 55
    })
    .await?;

    create!(Post {
        author_id: ada.id,
        title: "Notes on the engine",
        votes: 50
    })
    .await?;
    create!(Post {
        author_id: ada.id,
        title: "A quiet day",
        votes: 2
    })
    .await?;
    create!(Post {
        author_id: grace.id,
        title: "Compilers",
        votes: 99
    })
    .await?;

    Ok(())
}

async fn names(filtered: laravel_model_filter::Filtered<Author>) -> laravel::Result<Vec<String>> {
    let mut names: Vec<String> = filtered.get().await?.into_iter().map(|author| author.name).collect();

    names.sort();

    Ok(names)
}

#[tokio::test]
async fn input_keys_call_the_matching_methods() -> laravel::Result<()> {
    let app = configure().create();

    app.scope(async || {
        seed().await?;

        assert_eq!(
            names(Author::filter(json!({ "name": "grace" }))).await?,
            ["Grace Hopper"]
        );
        // `company_id` calls `company`, `min_age` calls `minAge`, and both must hold.
        assert_eq!(
            names(Author::filter(json!({ "company_id": 1, "min_age": 50 }))).await?,
            ["Grace Hopper"]
        );
        assert_eq!(
            names(Author::filter(json!({ "company_id": "2" }))).await?,
            ["Linus Torvalds"]
        );
        // Nothing to filter by returns every row.
        assert_eq!(names(Author::filter(Input::new())).await?.len(), 3);

        Ok(())
    })
    .await
}

#[tokio::test]
async fn empty_input_and_blacklisted_methods_are_ignored() -> laravel::Result<()> {
    let app = configure().create();

    app.scope(async || {
        seed().await?;

        let filtered =
            Author::filter(json!({ "name": "", "company_id": null, "min_age": [], "secret": 1, "unknown": 5 }));

        // The empty values are gone; `secret` and `unknown` are input, but no callable method answers them.
        assert_eq!(filtered.input().keys().collect::<Vec<_>>().len(), 2);
        assert_eq!(names(filtered).await?.len(), 3);
        assert_eq!(names(Author::filter(json!({ "secret": 1 }))).await?.len(), 3);

        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_relation_filter_adds_an_exists_subquery() -> laravel::Result<()> {
    let app = configure().create();

    app.scope(async || {
        seed().await?;

        // `post_title` is `title` for the post filter.
        assert_eq!(
            names(Author::filter(json!({ "post_title": "engine" }))).await?,
            ["Ada Lovelace"]
        );
        assert_eq!(
            names(Author::filter(json!({ "post_title": "compilers" }))).await?,
            ["Grace Hopper"]
        );
        // Both related keys must hold on the same post: Ada has no post with "quiet" and 10 or more votes.
        assert!(
            names(Author::filter(json!({ "post_title": "quiet", "votes": 10 })))
                .await?
                .is_empty()
        );
        assert_eq!(
            names(Author::filter(json!({ "post_title": "quiet", "votes": 1 }))).await?,
            ["Ada Lovelace"]
        );
        // Parent and relation input together.
        assert_eq!(
            names(Author::filter(json!({ "company_id": 1, "votes": 60 }))).await?,
            ["Grace Hopper"]
        );
        assert!(
            names(Author::filter(json!({ "company_id": 2, "votes": 1 })))
                .await?
                .is_empty()
        );

        Ok(())
    })
    .await
}

#[tokio::test]
async fn relations_can_be_disabled_and_local_constraints_apply_without_input() -> laravel::Result<()> {
    let app = configure().create();

    app.scope(async || {
        seed().await?;

        let without_relations = Author::model_filter().relations_enabled(false);

        assert_eq!(
            names(Author::filter_with(
                json!({ "post_title": "engine" }),
                without_relations
            ))
            .await?
            .len(),
            3
        );

        // A local constraint (`related()` in the PHP package) needs no input.
        let popular = Author::model_filter().related("posts", Author::posts, Post::votes.ge(90));

        assert_eq!(
            names(Author::filter_with(Input::new(), popular)).await?,
            ["Grace Hopper"]
        );

        // `setup` and an input-dependent local constraint share one exists subquery with the filter.
        let spec = RelationFilter::new()
            .keys(["title"])
            .filter(post_filter())
            .setup(|conditions| conditions.and(Post::votes.ge(10)))
            .add_related(|input| input.get("min_votes").map(|votes| Post::votes.ge(number(votes))));
        let combined = ModelFilter::<Builder<Author>>::new().relation_filter("posts", Author::posts, spec);

        assert_eq!(
            names(Author::filter_with(
                json!({ "title": "o", "min_votes": 60 }),
                combined.clone()
            ))
            .await?,
            ["Grace Hopper"]
        );
        assert_eq!(
            names(Author::filter_with(json!({ "title": "o" }), combined)).await?,
            ["Ada Lovelace", "Grace Hopper"]
        );

        Ok(())
    })
    .await
}

#[tokio::test]
async fn setup_scopes_every_filter() -> laravel::Result<()> {
    let app = configure().create();

    app.scope(async || {
        seed().await?;

        let adults = Author::model_filter().setup(|query, input| {
            input.insert("min_age", 50);
            query
        });

        assert_eq!(
            names(Author::filter_with(json!({ "company_id": 1 }), adults)).await?,
            ["Grace Hopper"]
        );

        Ok(())
    })
    .await
}

#[tokio::test]
async fn pagination_keeps_the_filters_in_the_page_links() -> laravel::Result<()> {
    let app = configure().create();

    app.scope(async || {
        seed().await?;

        let page = Author::filter(json!({ "company_id": 1, "name": "", "tags": ["a", "b"] }))
            .scope(|query| query.order_by(Author::id.asc()))
            .paginate_filter(1)
            .await?;

        assert_eq!(page.items().len(), 1);
        assert_eq!(page.items()[0].name, "Ada Lovelace");

        let next = page.next_page_url().unwrap_or_default();

        assert!(next.contains("company_id=1"), "{next}");
        assert!(next.contains("page=2"), "{next}");
        // The empty `name` is not a used filter, so it is not in the links.
        assert!(!next.contains("name="), "{next}");
        assert!(next.contains("tags%5B0%5D=a") || next.contains("tags[0]=a"), "{next}");

        let simple = Author::filter(json!({ "company_id": 1 }))
            .scope(|query| query.order_by(Author::id.asc()))
            .simple_paginate_filter(1)
            .await?;

        assert!(simple.next_page_url().unwrap_or_default().contains("company_id=1"));

        let named = Author::filter(json!({ "company_id": 1 }))
            .scope(|query| query.order_by(Author::id.asc()))
            .paginate_filter_named(1, "authors", 2)
            .await?;

        assert_eq!(named.items()[0].name, "Grace Hopper");
        assert!(named.previous_page_url().unwrap_or_default().contains("company_id=1"));

        Ok(())
    })
    .await
}

#[tokio::test]
async fn the_page_size_comes_from_the_config_section() -> laravel::Result<()> {
    let app = configure().with_env("PAGINATION_LIMIT_DEFAULT", "2").create();

    app.scope(async || {
        seed().await?;

        assert_eq!(EloquentFilterConfig::current().paginate_limit, 2);

        let page = Author::filter(Input::new()).paginate_filter(None).await?;

        assert_eq!(page.items().len(), 2);

        // An explicit size wins; `0` falls back to the config like PHP's `?:`.
        assert_eq!(Author::filter(Input::new()).paginate_filter(3).await?.items().len(), 3);
        assert_eq!(Author::filter(Input::new()).paginate_filter(0).await?.items().len(), 2);

        Ok(())
    })
    .await
}

#[tokio::test]
async fn the_default_page_size_is_fifteen_without_the_provider() -> laravel::Result<()> {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(|config, _| {
            let mut connection = ConnectionConfig::new("sqlite::memory:");
            connection.max_connections = 1;
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .create();

    app.scope(async || {
        assert_eq!(EloquentFilterConfig::current().paginate_limit, 15);

        Ok(())
    })
    .await
}

#[tokio::test]
async fn the_like_scopes_escape_their_value() -> laravel::Result<()> {
    let app = configure().create();

    app.scope(async || {
        seed().await?;

        assert_eq!(Author::query().where_like("name", "ovel").count().await?, 1);
        assert_eq!(
            Author::query().where_begins_with(Author::name, "Grace").count().await?,
            1
        );
        assert_eq!(Author::query().where_ends_with("name", "Hopper").count().await?, 1);
        assert_eq!(Author::query().where_like("name", "%").count().await?, 0);

        Ok(())
    })
    .await
}

/// A scratch directory that is the application's base path.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "laravel-model-filter-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&path).expect("the scratch directory should be creatable");
        Self(path)
    }

    fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.0.join(relative)).unwrap_or_else(|error| panic!("{relative}: {error}"))
    }

    fn exists(&self, relative: &str) -> bool {
        self.0.join(relative).exists()
    }

    fn write(&self, relative: &str, contents: &str) {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("the directory should be creatable");
        std::fs::write(path, contents).expect("the file should be writable");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

fn command_app(base: &Path) -> ApplicationBuilder {
    Application::configure().for_testing(base).with_providers(|providers| {
        providers.add(ModelFilterServiceProvider);
    })
}

#[tokio::test]
async fn model_filter_writes_a_filter_and_registers_the_module() -> laravel::Result<()> {
    let base = Scratch::new();
    let app = command_app(&base).create();

    app.scope(async || {
        app.command("model:filter user")
            .await
            .assert_successful()
            .assert_error_output_contains("UserFilter Created Successfully!");

        let filter = base.read("src/model_filters/user_filter.rs");

        assert!(
            filter.contains("pub fn user_filter() -> ModelFilter<Builder<User>>"),
            "{filter}"
        );
        assert!(filter.contains("use crate::models::User;"), "{filter}");
        assert_eq!(base.read("src/model_filters/mod.rs"), "pub mod user_filter;\n");

        // A nested name declares every module on the way down; the suffix is not doubled.
        app.command("model:filter Admin/ReportFilter").await.assert_successful();

        assert!(base.exists("src/model_filters/admin/report_filter.rs"));
        assert_eq!(base.read("src/model_filters/admin/mod.rs"), "pub mod report_filter;\n");
        assert_eq!(
            base.read("src/model_filters/mod.rs"),
            "pub mod user_filter;\npub mod admin;\n"
        );

        Ok(())
    })
    .await
}

#[tokio::test]
async fn model_filter_refuses_to_overwrite_without_force() -> laravel::Result<()> {
    let base = Scratch::new();
    let app = command_app(&base).create();

    app.scope(async || {
        base.write("src/model_filters/user_filter.rs", "// mine\n");

        app.command("model:filter User")
            .await
            .assert_failed()
            .assert_error_output_contains("Already Exists!");
        assert_eq!(base.read("src/model_filters/user_filter.rs"), "// mine\n");

        app.command("model:filter User --force").await.assert_successful();
        assert!(
            base.read("src/model_filters/user_filter.rs")
                .contains("pub fn user_filter()")
        );

        app.command("model:filter ../Evil")
            .await
            .assert_failed()
            .assert_error_output_contains("cannot be used as a filter name");
        assert!(!base.exists("src/Evil_filter.rs"));

        Ok(())
    })
    .await
}

#[tokio::test]
async fn model_filter_honours_the_configured_paths_and_stub() -> laravel::Result<()> {
    let base = Scratch::new();

    base.write(
        "stubs/filter.stub",
        "// {{class}} in {{namespace}} for {{model_path}}::{{model}} as {{function}}\n",
    );

    let app = command_app(&base)
        .with_envs([
            ("ELOQUENTFILTER_PATH", "app/filters"),
            ("ELOQUENTFILTER_NAMESPACE", "crate::filters"),
            ("ELOQUENTFILTER_MODEL_PATH", "crate::entities"),
            ("ELOQUENTFILTER_STUB", "stubs/filter.stub"),
        ])
        .create();

    app.scope(async || {
        app.command("model:filter Post --noregister").await.assert_successful();

        assert_eq!(
            base.read("app/filters/post_filter.rs"),
            "// PostFilter in crate::filters for crate::entities::Post as post_filter\n"
        );
        assert!(!base.exists("app/filters/mod.rs"));

        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_missing_stub_fails_the_command() -> laravel::Result<()> {
    let base = Scratch::new();
    let app = command_app(&base).with_env("ELOQUENTFILTER_STUB", "nope.stub").create();

    app.scope(async || {
        app.command("model:filter Post")
            .await
            .assert_failed()
            .assert_error_output_contains("does not exist or is unreadable");
        assert!(!base.exists("src/model_filters/post_filter.rs"));

        Ok(())
    })
    .await
}
