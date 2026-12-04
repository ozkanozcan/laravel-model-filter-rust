//! The framework-independent core: filter a list of rows with input keys.
//!
//! ```shell
//! cargo run --example plain --no-default-features
//! ```

use laravel_model_filter::{Input, ModelFilter};

#[derive(Debug, Clone)]
struct User {
    name: &'static str,
    company: u32,
    active: bool,
}

fn main() {
    let users = vec![
        User {
            name: "Ada",
            company: 1,
            active: true,
        },
        User {
            name: "Grace",
            company: 1,
            active: false,
        },
        User {
            name: "Linus",
            company: 2,
            active: true,
        },
    ];

    // The "query" is the list of rows; every method narrows it. With a database it is a `Builder`.
    let filter = ModelFilter::<Vec<User>>::new()
        .method("name", |users, value| {
            let needle = value.as_str().unwrap_or_default().to_lowercase();

            users
                .into_iter()
                .filter(|user| user.name.to_lowercase().contains(&needle))
                .collect()
        })
        // `company_id` drops its `_id` suffix, so the method is `company`.
        .method("company", |users, value| {
            let company = value.as_u64().unwrap_or_default();

            users
                .into_iter()
                .filter(|user| u64::from(user.company) == company)
                .collect()
        })
        .method("active", |users, value| {
            let active = value.as_bool().unwrap_or_default();

            users.into_iter().filter(|user| user.active == active).collect()
        })
        .blacklist_method("secret");

    // Empty values are dropped before any method runs, like the empty `name` here.
    let input = Input::new().with("company_id", 1).with("active", true).with("name", "");
    let applied = filter.handle(users, input);

    for user in &applied.query {
        println!("{} (company {})", user.name, user.company);
    }

    println!("used input: {:?}", applied.input);
}
