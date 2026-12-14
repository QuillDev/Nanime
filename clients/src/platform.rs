use crate::AppState;
use rune::{AppHandle, El};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

pub(crate) static HANDLE: Mutex<Option<AppHandle<AppState>>> = Mutex::new(None);

pub(crate) fn update(f: impl FnOnce(&mut AppState) + Send + 'static) {
    if let Some(handle) = HANDLE.lock().unwrap().clone() {
        handle.update(move |s, tx| {
            f(s);
            tx.request_poll();
        });
    }
}

// Never hold the callback lock while calling the platform or updating Rune.
// Drain pending reads on sign-out so the next account cannot receive them.
type Callback = Box<dyn FnOnce(&mut AppState, u16, Vec<u8>) + Send>;
static REQUESTS: std::sync::LazyLock<Mutex<HashMap<u32, Callback>>> =
    std::sync::LazyLock::new(Default::default);
static ID: AtomicU32 = AtomicU32::new(1);

pub(crate) fn clear() {
    REQUESTS.lock().unwrap().clear();
}

pub(crate) fn response(id: u32, status: u16, bytes: Vec<u8>) {
    update(move |s| {
        let callback = REQUESTS.lock().unwrap().remove(&id);
        if let Some(done) = callback {
            done(s, status, bytes)
        }
    });
}

pub(crate) fn request(
    method: &str,
    path: &str,
    body: Option<Value>,
    done: impl FnOnce(&mut AppState, u16, Vec<u8>) + Send + 'static,
) {
    let id = ID.fetch_add(1, Ordering::Relaxed);
    REQUESTS.lock().unwrap().insert(id, Box::new(done));
    if !path.starts_with('/')
        || path.starts_with("//")
        || path.contains('\\')
        || path.chars().any(char::is_control)
    {
        return response(id, 0, vec![]);
    }
    let body = body.map(|v| v.to_string());
    #[cfg(target_os = "android")]
    send(serde_json::json!({"op":"http","id":id,"method":method,"path":path,"body":body}));
    #[cfg(target_arch = "wasm32")]
    {
        let method = method.to_owned();
        let path = path.to_owned();
        wasm_bindgen_futures::spawn_local(async move {
            let (status, bytes) = fetch(&method, &path, body).await.unwrap_or_default();
            response(id, status, bytes);
        });
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        let _ = (method, body);
        response(id, 0, vec![]);
    }
}

#[cfg(target_arch = "wasm32")]
async fn fetch(
    method: &str,
    path: &str,
    body: Option<String>,
) -> Result<(u16, Vec<u8>), wasm_bindgen::JsValue> {
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{RequestInit, RequestRedirect, Response};
    let window = web_sys::window().ok_or(JsValue::NULL)?;
    let init = RequestInit::new();
    init.set_method(method);
    init.set_mode(web_sys::RequestMode::SameOrigin);
    init.set_cache(web_sys::RequestCache::NoStore);
    init.set_redirect(RequestRedirect::Error);
    if let Some(body) = body {
        let headers = web_sys::Headers::new()?;
        headers.set("Content-Type", "application/json")?;
        init.set_headers(&headers);
        init.set_body(&JsValue::from_str(&body));
    }
    let res: Response = JsFuture::from(window.fetch_with_str_and_init(path, &init))
        .await?
        .dyn_into()?;
    let bytes = JsFuture::from(res.array_buffer()?).await?;
    Ok((res.status(), js_sys::Uint8Array::new(&bytes).to_vec()))
}

pub(crate) fn send(command: Value) {
    #[cfg(target_os = "android")]
    crate::android::send(&command.to_string());
    #[cfg(target_arch = "wasm32")]
    crate::web::send(&command.to_string());
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = command;
}

pub(crate) fn surface() -> El {
    #[cfg(target_arch = "wasm32")]
    {
        crate::web::surface()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        rune::el().w_full().h_full()
    }
}
