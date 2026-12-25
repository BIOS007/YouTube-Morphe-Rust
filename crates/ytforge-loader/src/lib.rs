//! JNI entrypoint for `libytforge.so` (`app.ytforge.bridge.YtForgeNative`).

pub mod state;

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jstring, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;
use ytforge_core::config::YTFORGE_VERSION;

fn get_string(env: &mut JNIEnv, input: &JString) -> String {
    env.get_string(input)
        .map(|s| s.into())
        .unwrap_or_default()
}

fn to_jstring(env: &JNIEnv, value: &str) -> jstring {
    env.new_string(value)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeGetVersion(
    env: JNIEnv,
    _class: JClass,
) -> jstring {
    to_jstring(&env, YTFORGE_VERSION)
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeInit(
    mut env: JNIEnv,
    _class: JClass,
    data_dir: JString,
    abi: JString,
    host_version: JString,
) -> jboolean {
    let dir = get_string(&mut env, &data_dir);
    let abi_s = get_string(&mut env, &abi);
    let host_v = get_string(&mut env, &host_version);
    match state::init_global(&dir, &abi_s, &host_v) {
        Ok(_) => JNI_TRUE,
        Err(_) => JNI_FALSE,
    }
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeSetLanguage(
    mut env: JNIEnv,
    _class: JClass,
    lang_tag: JString,
) {
    let lang = get_string(&mut env, &lang_tag);
    if let Some(st) = state::get_global() {
        st.set_device_language(&lang);
    }
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeGetUi(
    mut env: JNIEnv,
    _class: JClass,
    screen_id: JString,
) -> jstring {
    let id = get_string(&mut env, &screen_id);
    let json = match state::get_global() {
        Some(st) => serde_json::to_string(&st.render_screen(&id)).unwrap_or_else(|_| "{}".into()),
        None => serde_json::json!({"error": "ytforge not initialized"}).to_string(),
    };
    to_jstring(&env, &json)
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeInvoke(
    mut env: JNIEnv,
    _class: JClass,
    screen_id: JString,
    action_id: JString,
    value: JString,
) -> jstring {
    let scr = get_string(&mut env, &screen_id);
    let act = get_string(&mut env, &action_id);
    let val = get_string(&mut env, &value);
    let json = match state::get_global() {
        Some(st) => serde_json::to_string(&st.invoke_action(&scr, &act, &val))
            .unwrap_or_else(|_| r#"{"ok":false,"message":"serialize error"}"#.into()),
        None => r#"{"ok":false,"message":"ytforge not initialized"}"#.to_string(),
    };
    to_jstring(&env, &json)
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeLookupVideo(
    mut env: JNIEnv,
    _class: JClass,
    video_id_or_url: JString,
) -> jstring {
    let raw = get_string(&mut env, &video_id_or_url);
    let json = match state::get_global() {
        Some(st) => serde_json::to_string(&st.lookup_video(&raw)).unwrap_or_else(|_| "{}".into()),
        None => serde_json::json!({"error": "ytforge not initialized"}).to_string(),
    };
    to_jstring(&env, &json)
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeLookupVideosBatch(
    mut env: JNIEnv,
    _class: JClass,
    video_ids_json: JString,
) -> jstring {
    let raw = get_string(&mut env, &video_ids_json);
    let json = match state::get_global() {
        Some(st) => serde_json::to_string(&st.lookup_videos_batch(&raw))
            .unwrap_or_else(|_| r#"{"items":[],"deduplicated_count":0,"cache_hit_videos":0,"errors":["serialize error"]}"#.into()),
        None => r#"{"items":[],"deduplicated_count":0,"cache_hit_videos":0,"errors":["ytforge not initialized"]}"#.to_string(),
    };
    to_jstring(&env, &json)
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeSearchIndex(
    mut env: JNIEnv,
    _class: JClass,
    query: JString,
    limit: jint,
) -> jstring {
    let q = get_string(&mut env, &query);
    let max_hits = if limit <= 0 { 15usize } else { limit as usize };
    let json = match state::get_global() {
        Some(st) => serde_json::to_string(&st.search_index(&q, max_hits))
            .unwrap_or_else(|_| r#"{"hits":[],"fts_enabled":false,"indexed_videos":0}"#.into()),
        None => r#"{"hits":[],"fts_enabled":false,"indexed_videos":0,"error":"ytforge not initialized"}"#.to_string(),
    };
    to_jstring(&env, &json)
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeIndexVideoMetadata(
    mut env: JNIEnv,
    _class: JClass,
    entry_json: JString,
) -> jboolean {
    let raw = get_string(&mut env, &entry_json);
    match state::get_global() {
        Some(st) if st.index_video_metadata(&raw) => JNI_TRUE,
        _ => JNI_FALSE,
    }
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeInspectStreams(
    mut env: JNIEnv,
    _class: JClass,
    input: JString,
    optional_player_json: JString,
) -> jstring {
    let inp = get_string(&mut env, &input);
    let pjson = get_string(&mut env, &optional_player_json);
    let opt = if pjson.trim().is_empty() {
        None
    } else {
        Some(pjson.as_str())
    };
    let json = match state::get_global() {
        Some(st) => serde_json::to_string(&st.inspect_streams(&inp, opt))
            .unwrap_or_else(|_| r#"{"streams":[],"warnings":["serialize error"]}"#.into()),
        None => r#"{"streams":[],"warnings":["ytforge not initialized"]}"#.to_string(),
    };
    to_jstring(&env, &json)
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeDownloadStream(
    mut env: JNIEnv,
    _class: JClass,
    url: JString,
    file_name: JString,
    connections: jint,
) -> jstring {
    let u = get_string(&mut env, &url);
    let name = get_string(&mut env, &file_name);
    let conns = if connections <= 0 { 4usize } else { connections as usize };
    let json = match state::get_global() {
        Some(st) => serde_json::to_string(&st.start_stream_download(&u, &name, conns))
            .unwrap_or_else(|_| r#"{"state":"failed","error":"serialize error"}"#.into()),
        None => r#"{"state":"failed","error":"ytforge not initialized"}"#.to_string(),
    };
    to_jstring(&env, &json)
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeGetDownloadStatus(
    env: JNIEnv,
    _class: JClass,
) -> jstring {
    let json = match state::get_global() {
        Some(st) => serde_json::to_string(&st.download_status())
            .unwrap_or_else(|_| r#"{"state":"idle"}"#.into()),
        None => r#"{"state":"idle"}"#.to_string(),
    };
    to_jstring(&env, &json)
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeCancelDownload(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    match state::get_global() {
        Some(st) if st.cancel_download() => JNI_TRUE,
        _ => JNI_FALSE,
    }
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeGetFloatingPillEnabled(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    match state::get_global() {
        Some(st) if st.is_floating_pill_enabled() => JNI_TRUE,
        _ => JNI_FALSE,
    }
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeGetPerfStats(
    env: JNIEnv,
    _class: JClass,
) -> jstring {
    let json = match state::get_global() {
        Some(st) => serde_json::to_string(&st.get_perf_snapshot())
            .unwrap_or_else(|_| r#"{"error":"serialize error"}"#.into()),
        None => r#"{"error":"ytforge not initialized"}"#.to_string(),
    };
    to_jstring(&env, &json)
}

#[no_mangle]
pub extern "system" fn Java_app_ytforge_bridge_YtForgeNative_nativeSetLoopbackProxy(
    env: JNIEnv,
    _class: JClass,
    enabled: jboolean,
) -> jstring {
    let on = enabled != JNI_FALSE;
    let json = match state::get_global() {
        Some(st) => serde_json::to_string(&st.toggle_proxy(on))
            .unwrap_or_else(|_| r#"{"running":false,"last_error":"serialize error"}"#.into()),
        None => r#"{"running":false,"last_error":"ytforge not initialized"}"#.to_string(),
    };
    to_jstring(&env, &json)
}
