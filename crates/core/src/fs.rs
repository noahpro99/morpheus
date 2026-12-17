//! The little the core keeps on disk (the account list, sessions), through
//! one door over `std::fs`. The SDK's own stores (SQLite) are chosen in
//! `session.rs`.

use std::{io, path::Path};

pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    std::fs::read(path)
}
pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    std::fs::write(path, bytes)
}
pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
    std::fs::remove_file(path)
}
pub fn remove_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    std::fs::remove_dir_all(path)
}
pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    std::fs::create_dir_all(path)
}
pub fn exists(path: impl AsRef<Path>) -> bool {
    path.as_ref().exists()
}
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    std::fs::rename(from, to)
}
/// Names of what is directly inside `dir`.
pub fn list(dir: impl AsRef<Path>) -> io::Result<Vec<String>> {
    Ok(std::fs::read_dir(dir)?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect())
}

/// Read a file as text.
pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(io::Error::other)
}

/// The same, as futures that keep disk work off the async threads
/// (`tokio::fs`).
pub mod nonblocking {
    use std::{io, path::Path};

    pub async fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
        tokio::fs::read(path.as_ref()).await
    }
    pub async fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
        tokio::fs::write(path.as_ref(), bytes.as_ref()).await
    }
    pub async fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
        tokio::fs::create_dir_all(path.as_ref()).await
    }
    pub async fn remove_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
        tokio::fs::remove_dir_all(path.as_ref()).await
    }
    pub async fn try_exists(path: impl AsRef<Path>) -> io::Result<bool> {
        tokio::fs::try_exists(path.as_ref()).await
    }
    pub async fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
        tokio::fs::rename(from.as_ref(), to.as_ref()).await
    }
}
