use ::laravel::config::{Config, Env};
use ::laravel::container::Registrar;
use ::laravel::foundation::ServiceProvider;

use super::command::MakeModelFilter;

/// Registers the `eloquentfilter` config section and the `model:filter` command.
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(laravel_model_filter::ModelFilterServiceProvider);
/// })
/// ```
///
/// The provider is optional: without it the filters work with the defaults, only `model:filter` is missing.
#[derive(Debug, Clone, Copy, Default)]
pub struct ModelFilterServiceProvider;

impl ServiceProvider for ModelFilterServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.commands().add::<MakeModelFilter>();
    }
}
