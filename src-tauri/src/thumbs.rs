//! Aperçus des images du téléphone, réduits et gardés en cache sur l'ordinateur.

use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::sync::{Condvar, Mutex};

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage};
use sha2::{Digest, Sha256};

use crate::adb::device::Device;
use crate::adb::types::RemoteEntry;
use crate::error::AppError;

/// Au-delà, le fichier n'est pas lu pour un aperçu.
pub const MAX_PREVIEW_BYTES: u64 = 30 * 1024 * 1024;
const SIDE: u32 = 256;
const QUALITY: u8 = 80;
const EXTENSIONS: [&str; 5] = ["jpg", "jpeg", "png", "webp", "gif"];

pub fn is_previewable(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext)),
        _ => false,
    }
}

/// Un aperçu par version du fichier : il change si la taille ou la date change.
pub fn cache_key(path: &str, size: u64, mtime: i64) -> String {
    hex::encode(Sha256::digest(format!("{path}\0{size}\0{mtime}")))
}

/// Aperçu JPEG d'au plus 256 px de côté, depuis le cache ou lu sur le téléphone.
pub fn thumbnail(dev: &dyn Device, entry: &RemoteEntry, cache_dir: &Path) -> Result<Vec<u8>, AppError> {
    let cached = cache_dir.join(format!("{}.jpg", cache_key(&entry.path, entry.size, entry.mtime)));
    if let Ok(bytes) = fs::read(&cached) {
        return Ok(bytes);
    }
    if entry.size > MAX_PREVIEW_BYTES {
        return Err(AppError::new("too-big", format!("{} octets", entry.size)));
    }
    let mut bytes = Vec::with_capacity(entry.size as usize);
    dev.pull(&entry.path, &mut bytes, &mut |_| {})?;
    let image = decode(&bytes).map_err(|e| AppError::new("read-failed", format!("{} : {e}", entry.path)))?;
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode_image(&on_white(&image.thumbnail(SIDE, SIDE)))
        .map_err(AppError::internal)?;
    // Le cache n'est qu'un bonus : une erreur d'écriture n'empêche pas l'aperçu.
    let tmp = cached.with_extension("tmp");
    if fs::create_dir_all(cache_dir)
        .and_then(|_| fs::write(&tmp, &out))
        .and_then(|_| fs::rename(&tmp, &cached))
        .is_err()
    {
        let _ = fs::remove_file(&tmp);
    }
    Ok(out)
}

/// Décode en tenant compte de l'orientation EXIF (photos prises téléphone tourné).
fn decode(bytes: &[u8]) -> image::ImageResult<DynamicImage> {
    let mut decoder = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// Le JPEG n'a pas de transparence : les pixels transparents deviennent blancs, pas noirs.
fn on_white(image: &DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    let rgba = image.to_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y).0;
        let a = p[3] as u32;
        let blend = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
        Rgb([blend(p[0]), blend(p[1]), blend(p[2])])
    })
}

/// Limite le nombre d'aperçus calculés en même temps.
pub struct Limiter {
    free: Mutex<usize>,
    released: Condvar,
}

pub struct Permit<'a>(&'a Limiter);

impl Limiter {
    pub fn new(slots: usize) -> Self {
        Self { free: Mutex::new(slots), released: Condvar::new() }
    }

    pub fn acquire(&self) -> Permit<'_> {
        let mut free = self.free.lock().unwrap();
        while *free == 0 {
            free = self.released.wait(free).unwrap();
        }
        *free -= 1;
        Permit(self)
    }
}

/// Deux aperçus à la fois : assez pour remplir l'écran sans ralentir le téléphone.
impl Default for Limiter {
    fn default() -> Self {
        Self::new(2)
    }
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        *self.0.free.lock().unwrap() += 1;
        self.0.released.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::mem::MemDevice;
    use crate::adb::types::EntryKind;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let img =
            image::RgbaImage::from_fn(width, height, |x, y| image::Rgba([(x % 256) as u8, (y % 256) as u8, 90, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn entry(path: &str, size: u64, mtime: i64) -> RemoteEntry {
        RemoteEntry {
            path: path.into(),
            name: path.rsplit('/').next().unwrap().into(),
            kind: EntryKind::File,
            size,
            mtime,
        }
    }

    #[test]
    fn is_previewable_by_extension() {
        assert!(is_previewable("a.JPG"));
        assert!(
            is_previewable("x.jpeg") && is_previewable("y.png") && is_previewable("z.webp") && is_previewable("g.gif")
        );
        assert!(!is_previewable("b.heic"));
        assert!(!is_previewable("c.mp4"));
        assert!(!is_previewable("jpg"));
    }

    #[test]
    fn cache_key_changes_with_mtime() {
        let a = cache_key("/sdcard/DCIM/a.jpg", 10, 1);
        assert_eq!(a.len(), 64);
        assert_eq!(a, cache_key("/sdcard/DCIM/a.jpg", 10, 1));
        assert_ne!(a, cache_key("/sdcard/DCIM/a.jpg", 10, 2));
        assert_ne!(a, cache_key("/sdcard/DCIM/a.jpg", 11, 1));
    }

    #[test]
    fn thumbnail_is_cached_and_small() {
        let cache = tempfile::tempdir().unwrap();
        let bytes = png(600, 400);
        let e = entry("/sdcard/Pictures/p.png", bytes.len() as u64, 5);
        let dev = MemDevice::new("S").with_file(&e.path, &bytes, 5);
        let thumb = thumbnail(&dev, &e, cache.path()).unwrap();
        let img = image::load_from_memory_with_format(&thumb, image::ImageFormat::Jpeg).unwrap();
        assert!(img.width() <= 256 && img.height() <= 256);
        assert_eq!(img.width(), 256);

        // Deuxième appel : le téléphone ne répond plus, l'aperçu vient du cache.
        dev.fail_next_pull(&e.path, 0);
        assert_eq!(thumbnail(&dev, &e, cache.path()).unwrap(), thumb);
    }

    #[test]
    fn too_big_image_is_refused() {
        let cache = tempfile::tempdir().unwrap();
        let e = entry("/sdcard/DCIM/huge.jpg", 40 * 1024 * 1024, 1);
        let dev = MemDevice::new("S").with_big_file(&e.path, e.size, 1);
        let err = thumbnail(&dev, &e, cache.path()).unwrap_err();
        assert_eq!(err.code, "too-big");
    }

    #[test]
    fn broken_image_is_an_error_and_not_cached() {
        let cache = tempfile::tempdir().unwrap();
        let e = entry("/sdcard/DCIM/broken.jpg", 9, 1);
        let dev = MemDevice::new("S").with_file(&e.path, b"pas image", 1);
        assert_eq!(thumbnail(&dev, &e, cache.path()).unwrap_err().code, "read-failed");
        assert_eq!(std::fs::read_dir(cache.path()).map(|d| d.count()).unwrap_or(0), 0);
    }

    #[test]
    fn transparent_pixels_become_white() {
        let cache = tempfile::tempdir().unwrap();
        let img = image::RgbaImage::from_pixel(10, 10, image::Rgba([0, 0, 0, 0]));
        let mut bytes = std::io::Cursor::new(Vec::new());
        img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let bytes = bytes.into_inner();
        let e = entry("/sdcard/Pictures/t.png", bytes.len() as u64, 1);
        let dev = MemDevice::new("S").with_file(&e.path, &bytes, 1);
        let thumb = image::load_from_memory(&thumbnail(&dev, &e, cache.path()).unwrap()).unwrap().to_rgb8();
        assert!(thumb.pixels().all(|p| p.0.iter().all(|&c| c > 240)), "{:?}", thumb.get_pixel(0, 0));
    }

    #[test]
    fn limiter_allows_two_at_a_time() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let limiter = Arc::new(Limiter::new(2));
        let running = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..6)
            .map(|_| {
                let (limiter, running, peak) = (limiter.clone(), running.clone(), peak.clone());
                std::thread::spawn(move || {
                    let _permit = limiter.acquire();
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    running.fetch_sub(1, Ordering::SeqCst);
                })
            })
            .collect();
        handles.into_iter().for_each(|h| h.join().unwrap());
        assert_eq!(peak.load(Ordering::SeqCst), 2);
    }
}
