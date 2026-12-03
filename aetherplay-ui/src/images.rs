//! Covers and avatars: disk cache + decode/resize off the UI thread. The UI
//! thread keeps a bounded set of ready images (see `Store`).

use crate::romm::{Api, cache_dir};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

fn key(url: &str) -> String {
    // FNV-1a, enough to name cache files.
    let mut h: u64 = 0xcbf29ce484222325;
    for b in url.split('?').next().unwrap_or(url).bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn file(url: &str) -> PathBuf {
    cache_dir().join("img").join(key(url))
}

pub fn decode(bytes: &[u8], max_w: u32, max_h: u32) -> Result<SharedPixelBuffer<Rgba8Pixel>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let img = if img.width() > max_w || img.height() > max_h { img.thumbnail(max_w, max_h) } else { img };
    let rgba = img.to_rgba8();
    Ok(SharedPixelBuffer::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height()))
}

/// Cover bytes from the disk cache, else from RomM (then cached).
pub async fn fetch(api: &Api, url: &str, max_w: u32, max_h: u32) -> Result<SharedPixelBuffer<Rgba8Pixel>, String> {
    let bytes = cached_bytes(api, url).await?;
    tokio::task::spawn_blocking(move || decode(&bytes, max_w, max_h)).await.map_err(|e| e.to_string())?
}

/// Window backdrop from a cover: a tiny, pre-blurred copy the GPU stretches
/// (RomM blurs the full-size image live, which is what made it heavy).
pub async fn backdrop(api: &Api, url: &str) -> Result<SharedPixelBuffer<Rgba8Pixel>, String> {
    let bytes = cached_bytes(api, url).await?;
    tokio::task::spawn_blocking(move || {
        let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
        // Smoky blur (RomM: blur + brightness 0.45): soft enough to stay
        // recognizable, darkened and slightly desaturated.
        let mut small = img.thumbnail(160, 160).blur(1.8).to_rgba8();
        for p in small.pixels_mut() {
            let [r, g, b, _] = p.0;
            let grey = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
            let smoke = |c: u8| ((grey + (c as f32 - grey) * 0.85) * 0.55).clamp(0.0, 255.0) as u8;
            p.0 = [smoke(r), smoke(g), smoke(b), 255];
        }
        Ok(SharedPixelBuffer::clone_from_slice(small.as_raw(), small.width(), small.height()))
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn cached_bytes(api: &Api, url: &str) -> Result<Vec<u8>, String> {
    let path = file(url);
    let bytes = match tokio::fs::read(&path).await {
        Ok(b) if !b.is_empty() => b,
        _ => {
            let b = api.bytes(url).await?;
            let _ = tokio::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).await;
            let _ = tokio::fs::write(&path, &b).await;
            b
        }
    };
    Ok(bytes)
}

/// Ready images on the UI thread, oldest dropped past `CAP` (thousands of
/// covers in memory would cost hundreds of megabytes).
pub struct Store {
    map: HashMap<String, slint::Image>,
    order: VecDeque<String>,
    pub pending: HashSet<String>,
    pub failed: HashSet<String>,
}

const CAP: usize = 400;

impl Store {
    pub fn new() -> Self {
        Self { map: HashMap::new(), order: VecDeque::new(), pending: HashSet::new(), failed: HashSet::new() }
    }

    pub fn get(&self, url: &str) -> Option<slint::Image> {
        self.map.get(url).cloned()
    }

    pub fn put(&mut self, url: String, img: slint::Image) {
        self.pending.remove(&url);
        if self.map.insert(url.clone(), img).is_none() {
            self.order.push_back(url);
        }
        while self.order.len() > CAP {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
    }
}

/// Console artwork shipped with the RomM interface (svg, else ico/png).
pub fn platform_icon(dirs: &[PathBuf], slug: &str, fs_slug: &str) -> Option<slint::Image> {
    for s in [slug, fs_slug] {
        let s = s.trim().to_lowercase();
        if s.is_empty() {
            continue;
        }
        for dir in dirs {
            let svg = dir.join(format!("{s}.svg"));
            if svg.exists()
                && let Ok(img) = slint::Image::load_from_path(&svg)
            {
                return Some(img);
            }
            for ext in ["ico", "png"] {
                let p = dir.join(format!("{s}.{ext}"));
                if let Ok(b) = std::fs::read(&p)
                    && let Ok(buf) = decode(&b, 256, 256)
                {
                    return Some(slint::Image::from_rgba8(buf));
                }
            }
        }
    }
    None
}
