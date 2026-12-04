//! The pure part of the `model:filter` generator: names, the stub and module registration.
//!
//! The command in the integration module reads and writes the files; everything that decides what goes into them
//! lives here, so it is tested without a file system.

use crate::error::{Error, Result};
use crate::naming::{snake, studly};

/// The stub used when the application does not set its own (`ELOQUENTFILTER_STUB`).
///
/// Placeholders: `{{class}}` (`UserFilter`), `{{function}}` (`user_filter`), `{{model}}` (`User`), `{{model_path}}`
/// (`crate::models`) and `{{namespace}}` (`crate::model_filters`, with the sub directories of a nested name).
pub const DEFAULT_STUB: &str = r#"//! The filter of [`{{model}}`]: input keys map to the methods registered below.

use laravel::db::Builder;
use laravel_model_filter::ModelFilter;

use {{model_path}}::{{model}};

/// `User::filter(input)` calls the method named after each input key: `name` for `name`, `company` for
/// `company_id`, `firstName` for `first_name`.
pub fn {{function}}() -> ModelFilter<Builder<{{model}}>> {
    ModelFilter::new()
    // .method("name", |query, value| query.filter({{model}}::name.contains(value.as_str().unwrap_or_default())))
}
"#;

/// A filter name that was parsed and checked: `Admin/UserProfile` gives class `UserProfileFilter`, function
/// `user_profile_filter`, model `UserProfile` and directories `admin`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterName {
    /// The directories below the filters directory, in snake case.
    pub directories: Vec<String>,
    /// The class name, always ending in `Filter`.
    pub class: String,
    /// The function (and file) name: the class name in snake case.
    pub function: String,
    /// The model the filter is for: the class name without `Filter`.
    pub model: String,
}

impl FilterName {
    /// Parse the argument of `model:filter`. Both `/` and `\` separate directories, parts are converted to
    /// StudlyCase and `Filter` is appended when it is missing (`makeClassName` of the PHP package).
    ///
    /// # Errors
    ///
    /// [`Error::InvalidName`] when a part is empty, is not made of letters, digits and underscores or starts with a
    /// digit, or when nothing is left of the name after removing `Filter`.
    pub fn parse(name: &str) -> Result<Self> {
        let invalid = |reason| Error::InvalidName {
            name: name.to_owned(),
            reason,
        };
        let mut parts: Vec<String> = name
            .replace('\\', "/")
            .split('/')
            .map(|part| {
                if part.is_empty() {
                    return Err(invalid("a part of the name is empty"));
                }

                if !part.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
                    return Err(invalid("only letters, digits, `_` and `-` are allowed"));
                }

                if part.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    return Err(invalid("a part of the name starts with a digit"));
                }

                Ok(studly(part))
            })
            .collect::<Result<_>>()?;

        let mut class = parts.pop().ok_or_else(|| invalid("the name is empty"))?;

        if !class.ends_with("Filter") {
            class.push_str("Filter");
        }

        let model = class.trim_end_matches("Filter").to_owned();

        if model.is_empty() {
            return Err(invalid("a filter needs a model name before `Filter`"));
        }

        Ok(Self {
            directories: parts.iter().map(|part| snake(part)).collect(),
            function: snake(&class),
            class,
            model,
        })
    }

    /// The path of the file relative to the filters directory: `admin/user_filter.rs`.
    #[must_use]
    pub fn relative_path(&self) -> String {
        let mut path = self.directories.join("/");

        if !path.is_empty() {
            path.push('/');
        }

        path.push_str(&self.function);
        path.push_str(".rs");
        path
    }
}

/// The values the stub placeholders are replaced with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StubValues {
    /// The parsed name.
    pub name: FilterName,
    /// The module path of the filters directory, such as `crate::model_filters`.
    pub namespace: String,
    /// The module path of the models, such as `crate::models`.
    pub model_path: String,
}

/// Replace the placeholders of a stub (`applyValuesToStub`). Unknown `{{words}}` are left as they are.
#[must_use]
pub fn render_stub(stub: &str, values: &StubValues) -> String {
    let mut namespace = values.namespace.clone();

    for directory in &values.name.directories {
        namespace.push_str("::");
        namespace.push_str(directory);
    }

    stub.replace("{{class}}", &values.name.class)
        .replace("{{function}}", &values.name.function)
        .replace("{{model}}", &values.name.model)
        .replace("{{model_path}}", &values.model_path)
        .replace("{{namespace}}", &namespace)
}

/// Add `pub mod <module>;` to the source of a `mod.rs`, unless the module is already declared. Returns the new
/// source.
#[must_use]
pub fn add_module(source: &str, module: &str) -> String {
    let declared = source.lines().any(|line| {
        let line = line.trim();

        line == format!("pub mod {module};")
            || line == format!("mod {module};")
            || line == format!("pub(crate) mod {module};")
    });

    if declared {
        return source.to_owned();
    }

    let mut out = source.to_owned();

    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }

    out.push_str(&format!("pub mod {module};\n"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_studly_and_get_the_filter_suffix() {
        let name = FilterName::parse("user_profile").expect("valid");

        assert_eq!(name.class, "UserProfileFilter");
        assert_eq!(name.function, "user_profile_filter");
        assert_eq!(name.model, "UserProfile");
        assert!(name.directories.is_empty());
        assert_eq!(name.relative_path(), "user_profile_filter.rs");
    }

    #[test]
    fn an_existing_suffix_is_kept_and_directories_are_snake_case() {
        let name = FilterName::parse("Admin\\Reports/UserFilter").expect("valid");

        assert_eq!(name.class, "UserFilter");
        assert_eq!(name.model, "User");
        assert_eq!(name.directories, ["admin", "reports"]);
        assert_eq!(name.relative_path(), "admin/reports/user_filter.rs");
    }

    #[test]
    fn bad_names_are_rejected() {
        for bad in ["", "a//b", "../x", "9lives", "a b", "Filter", "a/Filter"] {
            assert!(FilterName::parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn the_stub_placeholders_are_replaced() {
        let values = StubValues {
            name: FilterName::parse("admin/user").expect("valid"),
            namespace: "crate::model_filters".into(),
            model_path: "crate::models".into(),
        };
        let out = render_stub(DEFAULT_STUB, &values);

        assert!(out.contains("pub fn user_filter() -> ModelFilter<Builder<User>>"));
        assert!(out.contains("use crate::models::User;"));
        assert!(!out.contains("{{"));
        assert_eq!(
            render_stub("{{namespace}} {{unknown}}", &values),
            "crate::model_filters::admin {{unknown}}"
        );
    }

    #[test]
    fn modules_are_added_once() {
        let once = add_module("", "user_filter");

        assert_eq!(once, "pub mod user_filter;\n");
        assert_eq!(add_module(&once, "user_filter"), once);
        assert_eq!(add_module("mod user_filter;", "user_filter"), "mod user_filter;");
        assert_eq!(add_module("pub mod a;", "b"), "pub mod a;\npub mod b;\n");
    }
}
