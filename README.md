# YouTube Morphe Rust (`YTForge v0.2.0`)

Companion **Morphe Patch Source (`.mpp`)** + **Rust Native Loader (`libytforge.so`)** + **Hybrid Plugin Runtime (QuickJS `.js` + `wasmi 2.0` `.wasm`)** inspired by Sunbird's thin-patch / thick-runtime architecture.

Designed to pair cleanly alongside **`MorpheApp/morphe-patches`** (official Morphe handles ads, GmsCore, and core YouTube mods; `YTForge` injects the Rust runtime, SQLite cache, DeArrow, Return YouTube Dislike, SponsorBlock, QuickJS + WebAssembly plugins, and a declarative Rust-driven Settings UI).

## Architecture

- **`crates/ytforge-core`**: DeArrow (`SHA-256` prefix lookup), RYD (with 429 backoff), SponsorBlock (skip + non-skip actionTypes), bundled SQLite TTL cache, HTTPS + FIPS 180-4 SHA-256 plugin registry verifier (`index.json`, supports `runtime: "js" | "wasm"`), and JSON UI-op wire schema (`ui_wire`).
- **`crates/ytforge-runtime`**: Hybrid plugin sandbox combining **QuickJS (`rquickjs 0.15`)** for hot-reload `.js` plugins and **WebAssembly (`wasmi 2.0`)** fuel-metered `.wasm` interpreter plugins (zero JIT / W^X — Android-safe) with shared capability gates (`http_public`, `storage`, `ui_toast`, `player_read`).
- **`crates/ytforge-loader`**: `libytforge.so` (`arm64-v8a` + `x86_64`) exposing JNI functions to `app.ytforge.bridge.YtForgeNative`.
- **`extensions/ytforge-bridge`**: Dependency-free Java DEX extension (`ytforge-bridge.mpe`) that loads `libytforge.so`, registers a dynamic App Shortcut (`YTForge`), supports `ACTION_OPEN_SETTINGS` and `ACTION_INSPECT_VIDEO`, manages the optional draggable floating mini-pill (no `SYSTEM_ALERT_WINDOW` permission required), and renders Rust UI-op JSON screens with a **pinned tab bar**.
- **`patches`**: Morphe patch module (`software.morphe.patches 2.3.1`) injecting `libytforge.so` (`extractNativeLibs="true"`), merging `ytforge-bridge.mpe`, inserting `YtForgeBridge.init(this)` in YouTube's `Application.onCreate()`, adding best-effort `settings_fragment_cairo.xml` entry, and offering optional `YTForge Safe Clone` (`default = false`).

## Quick Build

```powershell
.\scripts\build-all.ps1 -GenerateList
```

Outputs:
- `patches/src/main/resources/ytforge/lib/{arm64-v8a,x86_64}/libytforge.so`
- `patches/build/libs/patches-*.mpp`
- `patches-list.json`

## Local Patching with `morphe-desktop`

```powershell
java -jar "F:\Dowload\Project\Tools\Morphe\morphe-desktop-2.8.0-all.jar" patch `
  -p "patches\build\libs\patches-0.2.0.mpp" `
  -p "https://github.com/MorpheApp/morphe-patches" `
  -o "out\youtube-morphe-ytforge.apk" `
  "path\to\clean-youtube.apk"
```

## Plugin Formats

### QuickJS (`.js`)

```js
// @id hello-video-info
// @name Hello Video Info
// @version 0.1.0
// @description Counts inspected videos and summarizes RYD/SponsorBlock hits
// @permissions player_read, storage, ui_toast

globalThis.ytforgePlugin = {
    onInit() { return "ready"; },
    onVideoLookup(ctxJson) { return "ok"; }
};
```

### WebAssembly (`wasmi` `.wasm` + `.wasm.json` sidecar)

Imports (linked strictly when listed in `permissions`):
- `ytforge.log(ptr: i32, len: i32)` (always allowed)
- `ytforge.toast(ptr: i32, len: i32)` (`ui_toast`)
- `ytforge.storage_inc(key_ptr: i32, key_len: i32) -> i32` (`storage`)

Exports:
- `memory` (required for string pointers)
- `on_init() -> i32` (optional)
- `on_video_lookup(likes: i32, dislikes: i32, sb_count: i32) -> i32` (optional)
