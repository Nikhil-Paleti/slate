//! Where files' bytes live. The rest of slate knows a file by its id and
//! goes through [`Store`], so the bytes can move to an object store later
//! without a change to the database, the API or any text that shows a file.

use std::future::Future;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use axum::body::Bytes;
use futures_util::stream::{self, Stream};
use tokio::io::AsyncReadExt;

pub type Fut<'a, T> = Pin<Box<dyn Future<Output = io::Result<T>> + Send + 'a>>;
pub type ByteStream = Pin<Box<dyn Stream<Item = io::Result<Bytes>> + Send>>;

/// Keeps files by id. A file's bytes never change under an id.
pub trait Store: Send + Sync {
    /// Keeps the finished file at `from`, which may be moved. An id that's
    /// already kept stays as it is.
    fn put<'a>(&'a self, id: &'a str, from: &'a Path) -> Fut<'a, ()>;
    /// The bytes in order, or `None` when nothing is kept under this id.
    fn open<'a>(&'a self, id: &'a str) -> Fut<'a, Option<ByteStream>>;
    /// Removes the file. Fine if it's gone already.
    fn remove<'a>(&'a self, id: &'a str) -> Fut<'a, ()>;
}

/// Files in a folder on this machine: `<dir>/<the id's last two characters>/<id>`.
/// The last ones, because ids start with the time and would all share the first.
pub struct Folder {
    dir: PathBuf,
}

impl Folder {
    /// Uses the folder at `dir`, making it if it's missing.
    pub fn open(dir: impl Into<PathBuf>) -> io::Result<Self> {
        let dir = dir.into();
        make_dir(&dir)?;
        Ok(Self { dir })
    }

    /// An id can't name a path: it has no dots or slashes.
    fn path(&self, id: &str) -> io::Result<PathBuf> {
        if !crate::model::valid_id(id) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file id"));
        }
        let shelf = &id[id.len().saturating_sub(2)..];
        Ok(self.dir.join(shelf).join(id))
    }
}

/// Makes a folder only slate's own user can read.
pub(super) fn make_dir(dir: &Path) -> io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

impl Store for Folder {
    fn put<'a>(&'a self, id: &'a str, from: &'a Path) -> Fut<'a, ()> {
        Box::pin(async move {
            let (to, from, dir) = (self.path(id)?, from.to_owned(), self.dir.clone());
            blocking(move || {
                if to.exists() {
                    return Ok(());
                }
                let shelf = to.parent().expect("a file sits on a shelf");
                if !shelf.exists() {
                    make_dir(shelf)?;
                    // The shelf's own name has to last as well.
                    std::fs::File::open(&dir)?.sync_all()?;
                }
                // On disk before it has its name, so a power cut can't leave
                // half a file under an id.
                std::fs::File::open(&from)?.sync_all()?;
                std::fs::rename(&from, &to)?;
                std::fs::File::open(shelf)?.sync_all()
            })
            .await
        })
    }

    fn open<'a>(&'a self, id: &'a str) -> Fut<'a, Option<ByteStream>> {
        Box::pin(async move {
            let file = match tokio::fs::File::open(self.path(id)?).await {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e),
            };
            let bytes = stream::unfold(Some(file), |file| async move {
                let mut file = file?;
                let mut buf = vec![0; 64 * 1024];
                match file.read(&mut buf).await {
                    Ok(0) => None,
                    Ok(n) => {
                        buf.truncate(n);
                        Some((Ok(Bytes::from(buf)), Some(file)))
                    }
                    Err(e) => Some((Err(e), None)),
                }
            });
            Ok(Some(Box::pin(bytes) as ByteStream))
        })
    }

    fn remove<'a>(&'a self, id: &'a str) -> Fut<'a, ()> {
        Box::pin(async move {
            match tokio::fs::remove_file(self.path(id)?).await {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        })
    }
}

/// Runs file work on tokio's blocking pool.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(io::Error::other)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::StreamExt;
    use std::os::unix::fs::PermissionsExt;

    async fn read(store: &dyn Store, id: &str) -> Option<Vec<u8>> {
        let mut bytes = store.open(id).await.unwrap()?;
        let mut all = Vec::new();
        while let Some(part) = bytes.next().await {
            all.extend(part.unwrap());
        }
        Some(all)
    }

    #[tokio::test]
    async fn keeps_reads_and_removes_a_file() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Folder::open(tmp.path().join("files")).unwrap();
        // More than one read's worth.
        let bytes: Vec<u8> = (0..200_000u32).map(|n| n as u8).collect();
        let from = tmp.path().join("in");
        std::fs::write(&from, &bytes).unwrap();
        store.put("0198-ab", &from).await.unwrap();
        assert!(tmp.path().join("files/ab/0198-ab").exists());
        assert!(!from.exists());
        assert_eq!(read(&store, "0198-ab").await, Some(bytes.clone()));

        // Bytes never change under an id.
        std::fs::write(&from, b"other").unwrap();
        store.put("0198-ab", &from).await.unwrap();
        assert_eq!(read(&store, "0198-ab").await, Some(bytes));

        store.remove("0198-ab").await.unwrap();
        store.remove("0198-ab").await.unwrap();
        assert_eq!(read(&store, "0198-ab").await, None);
    }

    #[tokio::test]
    async fn an_id_never_leaves_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Folder::open(tmp.path().join("files")).unwrap();
        std::fs::write(tmp.path().join("secret"), b"x").unwrap();
        for id in ["../secret", "..", "/etc/passwd", "a/b", "", "a.b"] {
            assert!(store.open(id).await.is_err(), "{id:?}");
            assert!(store.remove(id).await.is_err(), "{id:?}");
        }
        assert_eq!(read(&store, "a").await, None, "one character is an id too");
    }

    #[test]
    fn only_slates_user_can_look() {
        let tmp = tempfile::tempdir().unwrap();
        Folder::open(tmp.path().join("files")).unwrap();
        let mode = std::fs::metadata(tmp.path().join("files")).unwrap();
        assert_eq!(mode.permissions().mode() & 0o777, 0o700);
    }
}
