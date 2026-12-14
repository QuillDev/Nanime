use super::*;
use rune::{Image, ImageCache, SurfaceFit};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

#[derive(Default)]
pub(super) struct Art {
    cache: Option<ImageCache>,
    images: HashMap<String, Option<Image>>,
    order: VecDeque<String>,
}

fn path(source: Option<&str>, width: u32, rel: &str) -> String {
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    if let Some(url) = source {
        params
            .append_pair("src", url)
            .append_pair("w", &width.to_string());
        format!("/api/art?{}", params.finish())
    } else {
        params.append_pair("path", rel);
        format!("/thumbnail?{}", params.finish())
    }
}

fn image_cache() -> ImageCache {
    ImageCache::new(Arc::new(|| crate::update(|_| {})))
}

impl Art {
    pub fn picture(&self, source: Option<&str>, width: u32, rel: &str, demo: bool) -> El {
        let base = el().fill(WHITE.alpha(0.05));
        if demo {
            let Some(Some(image)) = source.and_then(|k| self.images.get(k)) else {
                return base;
            };
            return base.pixels_fit(image.pixels(), SurfaceFit::Fill);
        }
        let url = path(source, width, rel);
        let key = format!("art:{width}:{rel}:{url}");
        let image = match self.images.get(&url) {
            Some(Some(image)) => base.pixels_fit(image.pixels(), SurfaceFit::Fill),
            _ => base,
        };
        image
            .key(key)
            .on_visible(move |s: &mut AppState, visible, tx| {
                tx.live_only();
                if visible && !s.demo && !s.library.art.images.contains_key(&url) {
                    fetch(s, url.clone());
                }
            })
    }

    pub fn fixture(&mut self, key: &str, bytes: &'static [u8]) {
        let image = self.cache.get_or_insert_with(image_cache).load(bytes);
        // Only headless snapshots need every image decoded by the first frame.
        #[cfg(target_os = "linux")]
        let _ = image.wait();
        self.images.insert(key.into(), Some(image));
    }
}

fn fetch(s: &mut AppState, url: String) {
    let generation = s.library.generation;
    let art = &mut s.library.art;
    art.images.insert(url.clone(), None);
    art.order.push_back(url.clone());
    if art.order.len() > 64
        && let Some(key) = art.order.pop_front()
    {
        art.images.remove(&key);
    }
    request("GET", &url.clone(), None, move |s, status, bytes| {
        if s.library.generation != generation || status != 200 || bytes.is_empty() {
            return;
        }
        let art = &mut s.library.art;
        let Some(slot) = art.images.get_mut(&url) else {
            return;
        };
        let cache = art.cache.get_or_insert_with(image_cache);
        *slot = Some(cache.load(bytes));
    });
}
