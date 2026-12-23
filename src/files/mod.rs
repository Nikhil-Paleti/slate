//! Files he adds to slate: for now, pictures in descriptions.

pub mod picture;
pub mod store;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Bytes;
use futures_util::{Stream, StreamExt};
use tokio::io::AsyncWriteExt;

use picture::Picture;
use store::{Folder, Store};

/// Where slate keeps files, cheap to clone.
#[derive(Clone)]
pub struct Files {
    pub store: Arc<dyn Store>,
    /// Where a file waits while it arrives.
    incoming: PathBuf,
}

/// Why a file wasn't taken.
#[derive(Debug)]
pub enum Refused {
    TooLarge,
    NotAPicture,
    /// The sender stopped halfway.
    CutShort,
    /// This machine's trouble, a full disk included.
    Io(io::Error),
}

impl From<io::Error> for Refused {
    fn from(e: io::Error) -> Self {
        Refused::Io(e)
    }
}

/// A picture that has arrived whole. Removed unless it's put in the store.
#[derive(Debug)]
pub struct Incoming {
    at: Scrap,
    pub size: u64,
    pub picture: Picture,
}

/// A file that's removed when this goes, unless it was moved away.
#[derive(Debug)]
struct Scrap(PathBuf);

impl Drop for Scrap {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Files {
    /// Files in a folder on this machine. What an earlier run left half
    /// arrived is cleared.
    pub fn in_folder(dir: &Path) -> io::Result<Self> {
        let incoming = dir.join("incoming");
        match std::fs::remove_dir_all(&incoming) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        store::make_dir(&incoming)?;
        Ok(Self {
            store: Arc::new(Folder::open(dir)?),
            incoming,
        })
    }

    /// Takes a picture in as it arrives, straight to disk, and stops the
    /// moment it's over `max` bytes.
    pub async fn receive<S, E>(&self, mut body: S, max: Option<u64>) -> Result<Incoming, Refused>
    where
        S: Stream<Item = Result<Bytes, E>> + Unpin,
    {
        let path = self.incoming.join(uuid::Uuid::now_v7().to_string());
        let mut file = tokio::fs::File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .await?;
        let at = Scrap(path.clone());
        let mut size = 0;
        while let Some(part) = body.next().await {
            let part = part.map_err(|_| Refused::CutShort)?;
            size += part.len() as u64;
            if max.is_some_and(|max| size > max) {
                return Err(Refused::TooLarge);
            }
            file.write_all(&part).await?;
        }
        file.flush().await?;
        let picture = tokio::task::spawn_blocking(move || {
            Ok::<_, io::Error>(picture::read(io::BufReader::new(std::fs::File::open(
                path,
            )?)))
        })
        .await
        .map_err(io::Error::other)??
        .ok_or(Refused::NotAPicture)?;
        Ok(Incoming { at, size, picture })
    }

    /// Keeps a picture that has arrived under `id`.
    pub async fn keep(&self, id: &str, file: &Incoming) -> io::Result<()> {
        self.store.put(id, &file.at.0).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::stream;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x02\x08\x06\0\0\0";

    fn body(parts: &[&'static [u8]]) -> impl Stream<Item = Result<Bytes, ()>> + Unpin + use<> {
        let parts: Vec<_> = parts.iter().map(|p| Ok(Bytes::from_static(p))).collect();
        stream::iter(parts)
    }

    fn waiting(dir: &Path) -> usize {
        std::fs::read_dir(dir.join("incoming")).unwrap().count()
    }

    #[tokio::test]
    async fn takes_a_picture_in_parts_and_keeps_it() {
        let tmp = tempfile::tempdir().unwrap();
        let files = Files::in_folder(tmp.path()).unwrap();
        let got = files
            .receive(body(&[&PNG[..5], &PNG[5..]]), Some(PNG.len() as u64))
            .await
            .unwrap();
        assert_eq!((got.size, got.picture.mime), (29, "image/png"));
        files.keep("0198-ab", &got).await.unwrap();
        drop(got);
        assert_eq!(waiting(tmp.path()), 0);
        assert_eq!(std::fs::read(tmp.path().join("ab/0198-ab")).unwrap(), PNG);
    }

    #[tokio::test]
    async fn leaves_nothing_behind_when_it_refuses() {
        let tmp = tempfile::tempdir().unwrap();
        let files = Files::in_folder(tmp.path()).unwrap();
        let over = files.receive(body(&[PNG]), Some(28)).await;
        assert!(matches!(over, Err(Refused::TooLarge)));
        let page = files.receive(body(&[b"<svg><script>"]), None).await;
        assert!(matches!(page, Err(Refused::NotAPicture)));
        let empty = files.receive(body(&[]), None).await;
        assert!(matches!(empty, Err(Refused::NotAPicture)));
        let half = stream::iter(vec![Ok(Bytes::from_static(PNG)), Err(())]);
        assert!(matches!(
            files.receive(half, None).await,
            Err(Refused::CutShort)
        ));
        drop(files.receive(body(&[PNG]), None).await.unwrap());
        assert_eq!(waiting(tmp.path()), 0);
    }

    #[test]
    fn clears_what_an_earlier_run_left() {
        let tmp = tempfile::tempdir().unwrap();
        Files::in_folder(tmp.path()).unwrap();
        std::fs::write(tmp.path().join("incoming/half"), b"x").unwrap();
        Files::in_folder(tmp.path()).unwrap();
        assert_eq!(waiting(tmp.path()), 0);
    }
}
