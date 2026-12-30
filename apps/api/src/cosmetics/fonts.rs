//! Name fonts (ADR 0094): a short fixed list every subscriber may pick from. The files are made by
//! `apps/api/assets/name-fonts/build.py`; the API puts them on the CDN when it starts, under a
//! folder with their hash, so a changed font is a new address and clients keep one for good.

use std::sync::LazyLock;

use bytes::Bytes;
use cyex_tv_shared::model::NameFont;
use cyex_tv_storage::{Put, StorageError, Store, cache_control_for, name_font_key, sigv4};
use sha2::{Digest, Sha256};

struct Font {
    id: &'static str,
    name: &'static str,
    file: &'static [u8],
    licence: &'static str,
}

macro_rules! font {
    ($id:literal, $name:literal) => {
        Font {
            id: $id,
            name: $name,
            file: include_bytes!(concat!("../../assets/name-fonts/", $id, ".woff2")),
            licence: include_str!(concat!("../../assets/name-fonts/licences/", $id, ".txt")),
        }
    };
}

/// In the order clients list them. An ID never changes its meaning; taking one away makes it show
/// as none for whoever picked it.
const FONTS: &[Font] = &[
    font!("bubble", "Bubble"),
    font!("retro", "Retro"),
    font!("brush", "Brush"),
    font!("script", "Script"),
    font!("pixel", "Pixel"),
    font!("gothic", "Gothic"),
    font!("metal", "Metal"),
    font!("elegant", "Elegant"),
    font!("slab", "Slab"),
];

/// Each font's hash, in the order of [`FONTS`].
static HASHES: LazyLock<Vec<String>> = LazyLock::new(|| {
    FONTS
        .iter()
        .map(|f| sigv4::hex(&Sha256::digest(f.file)))
        .collect()
});

/// The catalog's fonts, with their addresses on `cdn`.
pub fn list(cdn: &str) -> Vec<NameFont> {
    let cdn = cdn.trim_end_matches('/');
    FONTS
        .iter()
        .zip(HASHES.iter())
        .map(|(f, hash)| NameFont {
            id: f.id.to_owned(),
            name: f.name.to_owned(),
            url: format!("{cdn}/{}", name_font_key(hash, "font.woff2")),
            license_url: format!("{cdn}/{}", name_font_key(hash, "license.txt")),
        })
        .collect()
}

/// The font as listed; none for an ID that isn't (any more).
pub fn known(id: &str) -> Option<&'static str> {
    FONTS.iter().map(|f| f.id).find(|known| *known == id)
}

/// The font's name as listed; none for an ID that isn't (any more).
pub fn name(id: &str) -> Option<&'static str> {
    FONTS.iter().find(|f| f.id == id).map(|f| f.name)
}

/// What a stored pick shows as.
pub fn shown(id: Option<String>) -> Option<String> {
    id.filter(|id| known(id).is_some())
}

/// Puts the fonts that aren't on the CDN yet there. Safe to run from several servers at once.
pub async fn publish(store: &Store) -> Result<(), StorageError> {
    for (font, hash) in FONTS.iter().zip(HASHES.iter()) {
        // The font goes last: once it is there, so is its licence.
        for (name, content_type, body) in [
            (
                "license.txt",
                "text/plain; charset=utf-8",
                font.licence.as_bytes(),
            ),
            ("font.woff2", "font/woff2", font.file),
        ] {
            let key = name_font_key(hash, name);
            if store.exists(&key).await? {
                continue;
            }
            let put = Put {
                content_type,
                cache_control: cache_control_for(&key),
            };
            store.put(&key, Bytes::from_static(body), put).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_are_small_woff2_files_with_an_open_licence() {
        for f in FONTS {
            assert!(f.file.starts_with(b"wOF2"), "{}", f.id);
            assert!(f.file.len() < 50_000, "{} is {}", f.id, f.file.len());
            assert!(f.licence.contains("SIL OPEN FONT LICENSE"), "{}", f.id);
            assert!(
                f.id.len() <= 32 && f.id.bytes().all(|b| b.is_ascii_lowercase()),
                "{}",
                f.id
            );
        }
        let mut ids: Vec<_> = FONTS.iter().map(|f| f.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), FONTS.len());
    }

    #[test]
    fn only_listed_fonts_show() {
        assert_eq!(shown(Some("retro".into())).as_deref(), Some("retro"));
        assert_eq!(shown(Some("gone".into())), None);
        assert_eq!(shown(None), None);
    }

    #[tokio::test]
    async fn every_listed_address_is_on_the_cdn() {
        let store = Store::memory();
        publish(&store).await.unwrap();
        publish(&store).await.unwrap();
        for font in list("https://cdn.test/") {
            for url in [&font.url, &font.license_url] {
                let key = url.strip_prefix("https://cdn.test/").unwrap();
                let object = store.get(key).await.unwrap().expect(url);
                assert!(object.cache_control.unwrap().contains("immutable"));
            }
        }
    }
}
