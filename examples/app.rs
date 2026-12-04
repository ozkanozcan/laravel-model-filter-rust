//! A model with a filter, a relation filter and a paginator that keeps the filters in its links.
//!
//! ```shell
//! cargo run --example app
//! ```
//!
//! The example boots a tiny application with an in-memory SQLite database. In a real application you register
//! `ModelFilterServiceProvider` in `src/app.rs` and call `User::filter(input)` from your handlers.

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, Builder};
use laravel::model::{HasMany, create, model};
use laravel_model_filter::{Conditions, Filterable, Input, ModelFilter, ModelFilterServiceProvider, RelationFilter};

#[model]
pub struct Author {
    pub id: i64,
    pub name: String,
    pub company_id: i64,
    #[has_many]
    pub posts: HasMany<Post>,
}

#[model]
pub struct Post {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
}

impl Filterable for Author {
    fn filter_query() -> Builder<Self> {
        Author::query()
    }

    fn model_filter() -> ModelFilter<Builder<Self>> {
        ModelFilter::<Builder<Self>>::new()
            // `name` in the input.
            .method("name", |query, value| {
                query.filter(Author::name.contains(value.as_str().unwrap_or_default()))
            })
            // `company_id` in the input: the `_id` suffix is dropped.
            .method("company", |query, value| {
                query.filter(Author::company_id.eq(value.as_i64().unwrap_or_default()))
            })
            // `post_title` in the input is `title` for the filter of the related model.
            .relation_filter(
                "posts",
                Author::posts,
                RelationFilter::new().key("post_title", "title").filter(
                    ModelFilter::<Conditions>::new().method("title", |conditions, value| {
                        conditions.and(Post::title.contains(value.as_str().unwrap_or_default()))
                    }),
                ),
            )
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> laravel::Result<()> {
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(ModelFilterServiceProvider);
        })
        .with_config(|config, _| {
            let mut connection = ConnectionConfig::new("sqlite::memory:");
            connection.max_connections = 1;
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .create();

    app.scope(async || {
        let connection = db::default_connection()?;

        connection
            .schema()
            .create("authors", |table| {
                table.id();
                table.string("name");
                table.big_integer("company_id");
            })
            .await?;
        connection
            .schema()
            .create("posts", |table| {
                table.id();
                table.big_integer("author_id");
                table.string("title");
            })
            .await?;

        let ada = create!(Author {
            name: "Ada",
            company_id: 1
        })
        .await?;
        create!(Author {
            name: "Grace",
            company_id: 2
        })
        .await?;
        create!(Post {
            author_id: ada.id,
            title: "Notes on the engine"
        })
        .await?;

        let input = Input::new()
            .with("company_id", 1)
            .with("post_title", "engine")
            .with("name", "");
        let page = Author::filter(input).paginate_filter(10).await?;

        for author in page.items() {
            println!("{}", author.name);
        }

        println!("next page: {:?}", page.next_page_url());

        Ok(())
    })
    .await
}
