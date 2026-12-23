//! What a file is, read from its own first bytes. The name and type its
//! sender gave don't count: slate serves these files from its own address,
//! so a page or an SVG calling itself a picture could run script there.

use std::io::{BufRead, Seek};

use imagesize::{Compression, ImageType};

/// A picture slate takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    /// The type it's served with.
    pub mime: &'static str,
    /// In pixels, as stored: a photo may say to be shown turned.
    pub width: u32,
    pub height: u32,
}

/// What to say when a file isn't one.
pub const NOT_A_PICTURE: &str = "slate takes PNG, JPEG, GIF, WebP and AVIF pictures. \
    Save a HEIC photo as JPEG first; browsers can't all show it.";

/// The picture in `bytes`, or `None` if it isn't one slate takes.
pub fn read(mut bytes: impl BufRead + Seek) -> Option<Picture> {
    let kind = imagesize::reader_type(&mut bytes).ok()?;
    let mime = match kind {
        ImageType::Png => "image/png",
        ImageType::Jpeg => "image/jpeg",
        ImageType::Gif => "image/gif",
        ImageType::Webp => "image/webp",
        ImageType::Heif(Compression::Av1) => "image/avif",
        _ => return None,
    };
    let size = kind.reader_size(&mut bytes).ok()?;
    let side = |n: usize| u32::try_from(n).ok().filter(|n| *n > 0);
    Some(Picture {
        mime,
        width: side(size.width)?,
        height: side(size.height)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn of(bytes: &[u8]) -> Option<(&'static str, u32, u32)> {
        read(Cursor::new(bytes)).map(|p| (p.mime, p.width, p.height))
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x02\x08\x06\0\0\0";
    const GIF: &[u8] = b"GIF89a\x03\0\x02\0\x80\0\0";
    const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0\
        \xff\xc0\0\x11\x08\0\x02\0\x03\x03\x01\x22\0\x02\x11\x01\x03\x11\x01";
    const WEBP: &[u8] =
        b"RIFF\x1e\0\0\0WEBPVP8 \x12\0\0\0\x30\x01\0\x9d\x01\x2a\x03\0\x02\0\0\0\0\0\0\0";

    fn avif(brand: &[u8; 4]) -> Vec<u8> {
        fn boxed(tag: &[u8; 4], inner: &[u8]) -> Vec<u8> {
            let len = (inner.len() as u32 + 8).to_be_bytes();
            [&len[..], tag, inner].concat()
        }
        let ispe = boxed(b"ispe", b"\0\0\0\0\0\0\0\x03\0\0\0\x02");
        let iprp = boxed(b"iprp", &boxed(b"ipco", &ispe));
        let meta = boxed(b"meta", &[b"\0\0\0\0", &iprp[..]].concat());
        let ftyp = boxed(b"ftyp", &[&brand[..], b"\0\0\0\0mif1", brand].concat());
        [ftyp, meta, boxed(b"mdat", &[0; 32])].concat()
    }

    #[test]
    fn reads_what_each_picture_is() {
        assert_eq!(of(PNG), Some(("image/png", 3, 2)));
        assert_eq!(of(GIF), Some(("image/gif", 3, 2)));
        assert_eq!(of(JPEG), Some(("image/jpeg", 3, 2)));
        assert_eq!(of(WEBP), Some(("image/webp", 3, 2)));
        assert_eq!(of(&avif(b"avif")), Some(("image/avif", 3, 2)));
    }

    #[test]
    fn takes_nothing_else() {
        for not in [
            &b""[..],
            b"hello",
            b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>",
            b"<?xml version='1.0'?><svg/>",
            b"<!doctype html><script>alert(1)</script>",
            b"%PDF-1.7",
            b"BM\x1e\0\0\0\0\0\0\0\x1a\0\0\0\x0c\0\0\0\x03\0\x02\0\x01\0\x18\0",
            &avif(b"heic"),
            // Cut short, or no size at all.
            &PNG[..12],
            &JPEG[..20],
            b"GIF89a\0\0\0\0\x80\0\0",
        ] {
            assert_eq!(of(not), None, "{:?}", String::from_utf8_lossy(not));
        }
    }
}
