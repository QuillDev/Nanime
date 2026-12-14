use std::cell::OnceCell;
use wasm_bindgen::prelude::*;

thread_local! {
    static MEDIA: OnceCell<js_sys::Function> = const { OnceCell::new() };
}

#[wasm_bindgen(js_name = bindMedia)]
pub fn bind_media(callback: js_sys::Function) {
    MEDIA.with(|host| {
        let _ = host.set(callback);
    });
}

#[wasm_bindgen(js_name = mediaEvent)]
pub fn media_event(json: &str) {
    crate::event(json);
}

#[wasm_bindgen(js_name = navigateBack)]
pub fn navigate_back() {
    crate::back();
}

pub(crate) fn send(json: &str) {
    MEDIA.with(|host| {
        if let Some(callback) = host.get() {
            let _ = callback.call1(&JsValue::UNDEFINED, &JsValue::from_str(json));
        }
    });
}

// The browser composites the decoder surface beneath Rune's transparent canvas.
pub(crate) fn surface() -> rune::El {
    rune::el().w_full().h_full()
}
