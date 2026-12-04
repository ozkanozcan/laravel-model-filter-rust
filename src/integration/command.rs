use std::path::{Path, PathBuf};

use ::laravel::config::Section;
use ::laravel::console::{Console, clap};

use super::config::EloquentFilterConfig;
use crate::generator::{DEFAULT_STUB, FilterName, StubValues, add_module, render_stub};

/// Create a new model filter, like `php artisan model:filter`.
///
/// `model:filter User` writes `src/model_filters/user_filter.rs` (the directory is `ELOQUENTFILTER_PATH`) and adds
/// `pub mod user_filter;` to the `mod.rs` of that directory. `model:filter Admin/User` writes
/// `src/model_filters/admin/user_filter.rs`. An existing file is never overwritten without `--force`.
#[derive(clap::Parser)]
#[command(name = "model:filter")]
pub struct MakeModelFilter {
    /// The name of the filter, such as `User`, `UserFilter` or `Admin/User`.
    name: String,
    /// Overwrite the file when it exists.
    #[arg(long)]
    force: bool,
    /// Write the file without adding it to the `mod.rs` files.
    #[arg(long)]
    noregister: bool,
}

#[::laravel::console::command]
impl MakeModelFilter {
    async fn handle(self, console: &mut Console, config: Section<EloquentFilterConfig>) -> ::laravel::Result<u8> {
        let base: PathBuf = ::laravel::config().app.base_path.clone();

        match self.run(&config, &base) {
            Ok(class) => {
                console.info(format!("{class} Created Successfully!"));

                Ok(0)
            }
            Err(message) => {
                console.error(message);

                Ok(1)
            }
        }
    }
}

impl MakeModelFilter {
    fn run(&self, config: &EloquentFilterConfig, base: &Path) -> Result<String, String> {
        let name = FilterName::parse(&self.name).map_err(|error| error.to_string())?;
        let directory = base.join(&config.path);
        let file = directory.join(name.relative_path());

        if file.exists() && !self.force {
            return Err(format!("{} Already Exists!", file.display()));
        }

        let stub = match config.stub.as_deref().filter(|path| !path.is_empty()) {
            Some(path) => {
                let path = base.join(path);

                std::fs::read_to_string(&path)
                    .map_err(|error| format!("File \"{}\" does not exist or is unreadable: {error}", path.display()))?
            }
            None => DEFAULT_STUB.to_owned(),
        };
        let values = StubValues {
            namespace: config.namespace.clone(),
            model_path: config.model_path.clone(),
            name: name.clone(),
        };

        write(&file, &render_stub(&stub, &values))?;

        if !self.noregister {
            register(&directory, &name)?;
        }

        Ok(name.class)
    }
}

/// Declare the module in every `mod.rs` from the filters directory down to the file.
fn register(directory: &Path, name: &FilterName) -> Result<(), String> {
    let mut current = directory.to_owned();
    let mut modules: Vec<&str> = name.directories.iter().map(String::as_str).collect();

    modules.push(&name.function);

    for module in modules {
        let file = current.join("mod.rs");
        let source = match std::fs::read_to_string(&file) {
            Ok(source) => source,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(format!("could not read {}: {error}", file.display())),
        };
        let updated = add_module(&source, module);

        if updated != source {
            write(&file, &updated)?;
        }

        current.push(module);
    }

    Ok(())
}

fn write(path: &Path, contents: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }

    std::fs::write(path, contents).map_err(|error| format!("could not write {}: {error}", path.display()))
}
