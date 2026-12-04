/// Everything that can go wrong in the framework-independent part of the crate.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A filter name cannot be turned into a Rust module, function and model name.
    #[error("`{name}` cannot be used as a filter name: {reason}")]
    InvalidName {
        /// The rejected text.
        name: String,
        /// Why it was rejected.
        reason: &'static str,
    },
}

/// A `Result` with this crate's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;
