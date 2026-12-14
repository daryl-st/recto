pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not read the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("this format is not supported")]
    Unsupported,
    #[error("the book is damaged: {0}")]
    Malformed(String),
    #[error("the book is protected by DRM")]
    Protected,
    #[error("the book needs a password")]
    Password,
    #[error("the book contains a file that is too large")]
    TooLarge,
    #[error("the library could not be read or saved: {0}")]
    Storage(#[from] rusqlite::Error),
    #[error("stopped")]
    Stopped,
    #[error("not found in the book")]
    NotFound,
}

impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        match e {
            zip::result::ZipError::Io(e) => Error::Io(e),
            zip::result::ZipError::FileNotFound => Error::NotFound,
            e => Error::Malformed(e.to_string()),
        }
    }
}
