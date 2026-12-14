//! All Rune entry points and host callbacks run on Android's UI thread.
use jni::objects::{GlobalRef, JByteArray, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use std::cell::RefCell;

thread_local! {
    static HOST: RefCell<Option<(JavaVM, GlobalRef)>> = const { RefCell::new(None) };
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_nanime_rune_preview_PreviewActivity_bind(
    env: JNIEnv,
    activity: JObject,
) {
    if let (Ok(vm), Ok(host)) = (env.get_java_vm(), env.new_global_ref(activity)) {
        HOST.set(Some((vm, host)));
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_nanime_rune_preview_PreviewActivity_unbind(
    env: JNIEnv,
    activity: JObject,
) {
    HOST.with_borrow_mut(|slot| {
        if let Some((_, host)) = slot
            && env.is_same_object(host, activity).unwrap_or(false)
        {
            *slot = None;
        }
    });
}

pub(crate) fn send(json: &str) {
    HOST.with_borrow(|slot| {
        let Some((vm, host)) = slot else { return };
        let Ok(mut env) = vm.get_env() else { return };
        let Ok(value) = env.new_string(json) else {
            return;
        };
        let value = env.auto_local(value);
        let _ = env.call_method(
            host,
            "command",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&value)],
        );
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_nanime_rune_preview_PreviewActivity_event(
    mut env: JNIEnv,
    _: JObject,
    json: JString,
) {
    if let Ok(value) = env.get_string(&json) {
        crate::event(&String::from(value));
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_nanime_rune_preview_PreviewActivity_response(
    env: JNIEnv,
    _: JObject,
    id: i32,
    status: i32,
    data: JByteArray,
) {
    if let Ok(bytes) = env.convert_byte_array(data) {
        crate::response(id as u32, status as u16, bytes);
    }
}
