//! Called before Flutter launches. Retain application context only through the store.
use android_native_keyring_store::{AndroidContext, Store};
use jni::{
    JNIEnv,
    objects::{JObject, JString},
};
use std::{path::PathBuf, sync::OnceLock};
pub static HOME: OnceLock<PathBuf> = OnceLock::new();

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_ciphershare_ciphershare_MainActivity_initializeStore(
    mut env: JNIEnv,
    _activity: JObject,
    app: JObject,
    path: JString,
) {
    if HOME.get().is_some() {
        return;
    }
    let Ok(dir) = env.get_string(&path).map(String::from) else {
        return;
    };
    let Ok(ctx) = AndroidContext::new(&mut env, &app) else {
        return;
    };
    if let Ok(store) = Store::new_with_context(ctx, Default::default()) {
        keyring_core::set_default_store(store);
        let _ = HOME.set(dir.into());
    }
}
