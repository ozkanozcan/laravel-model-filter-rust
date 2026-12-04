//! The string helpers the filter needs: `Str::studly`, `Str::camel` and `Str::snake` of Laravel.

/// `my_awesome-key` becomes `MyAwesomeKey`: the first letter of every word is uppercased, `-` and `_` split words.
#[must_use]
pub fn studly(value: &str) -> String {
    value.split(['-', '_', ' ']).map(upper_first).collect::<String>()
}

/// `my_awesome_key` becomes `myAwesomeKey`: [`studly`] with a lowercase first letter.
#[must_use]
pub fn camel(value: &str) -> String {
    lower_first(&studly(value))
}

/// `UserProfileFilter` becomes `user_profile_filter`.
#[must_use]
pub fn snake(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::with_capacity(value.len() + 4);

    for (index, &current) in chars.iter().enumerate() {
        if current == '-' || current == ' ' {
            out.push('_');
            continue;
        }

        if current.is_uppercase() {
            let previous = index.checked_sub(1).map(|at| chars[at]);
            let next = chars.get(index + 1).copied();
            let boundary = match previous {
                None | Some('_' | '-' | ' ') => false,
                Some(before) if before.is_lowercase() || before.is_ascii_digit() => true,
                Some(_) => next.is_some_and(char::is_lowercase),
            };

            if boundary {
                out.push('_');
            }

            out.extend(current.to_lowercase());
        } else {
            out.push(current);
        }
    }

    out
}

fn upper_first(word: &str) -> String {
    let mut chars = word.chars();

    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn lower_first(word: &str) -> String {
    let mut chars = word.chars();

    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The method name an input key maps to.
///
/// With `drop_id` a trailing `_id` is removed (`company_id` becomes `company`), every `.` is removed, and with
/// `camel_cased` the result is converted to camelCase (`first_name` becomes `firstName`). This is
/// `ModelFilter::getFilterMethod` of the PHP package.
#[must_use]
pub fn filter_method_name(key: &str, drop_id: bool, camel_cased: bool) -> String {
    let stripped = if drop_id {
        key.strip_suffix("_id").unwrap_or(key)
    } else {
        key
    };
    let name = stripped.replace('.', "");

    if camel_cased { camel(&name) } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studly_and_camel_follow_laravel() {
        assert_eq!(studly("my_awesome-key"), "MyAwesomeKey");
        assert_eq!(camel("my_awesome_key"), "myAwesomeKey");
        assert_eq!(camel("name"), "name");
        assert_eq!(camel("Name"), "name");
        assert_eq!(camel("a__b"), "aB");
        assert_eq!(camel(""), "");
    }

    #[test]
    fn snake_handles_words_digits_and_acronyms() {
        assert_eq!(snake("UserProfileFilter"), "user_profile_filter");
        assert_eq!(snake("APIUserFilter"), "api_user_filter");
        assert_eq!(snake("Oauth2ClientFilter"), "oauth2_client_filter");
        assert_eq!(snake("user_filter"), "user_filter");
    }

    #[test]
    fn filter_method_names_drop_ids_dots_and_snake_case() {
        assert_eq!(filter_method_name("company_id", true, true), "company");
        assert_eq!(filter_method_name("company_id", false, true), "companyId");
        assert_eq!(filter_method_name("first_name", true, true), "firstName");
        assert_eq!(filter_method_name("first_name", true, false), "first_name");
        assert_eq!(filter_method_name("my.dotted.key", true, false), "mydottedkey");
        assert_eq!(filter_method_name("id", true, true), "id");
        assert_eq!(filter_method_name("_id", true, true), "");
    }
}
