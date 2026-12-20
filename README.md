# YouTube Morphe Rust (`YTForge v0.3.0`)

Companion **Morphe Patch Source (`.mpp`)** + **Rust Native Loader (`libytforge.so`)** + **Hybrid Plugin Runtime (QuickJS `.js` + `wasmi 2.0` `.wasm`)** inspired by Sunbird's thin-patch / thick-runtime architecture.

Pairs cleanly alongside **`MorpheApp/morphe-patches`** (official Morphe handles ads, GmsCore, and core YouTube mods up to `21.35.448`; `YTForge` adds the Rust companion engine, SQLite cache, DeArrow, Return YouTube Dislike, SponsorBlock, QuickJS + WebAssembly plugins, and a clean Rust-driven Settings UI).

> **Honest Scope Note:** In YouTube Morphe + YTForge, **only the YTForge companion engine** (DeArrow, RYD, SponsorBlock, SQLite cache, QuickJS, `wasmi`, UI-wire) runs in Rust (`10–19 ms` warm-DB cold-process init; `183 ms` first-run DB schema creation; instant SQLite cache hits). Roughly **95%** of the YouTube UI and player remains Google's Java/Kotlin + Litho + `libgoogle3.so`. If you want maximum size & RAM savings instead, see standalone **`RustForgeYT v1.2.0`** (`F:\Dowload\Project\YouTube-Rust-Client`: `7.94 MiB` APK, `112.3 MB PSS` RAM — **71.7% less** than official YouTube `21.51.370` at `397.5 MB PSS`).

## What's New in `v0.3.0`

- **Simple Mode by Default**: Friendly, jargon-free single Settings screen with auto-detected **Thai / English (`Auto / ไทย / English`)**, Clear Cache with plain item count, and clean toggles for DeArrow, Dislikes (RYD), and SponsorBlock.
- **Floating Quick Button OFF by Default**: No floating pill covering YouTube thumbnails on first launch; toggle it anytime from YTForge Settings (or open YTForge via the App Shortcut / YouTube Settings menu).
- **Developer Mode Toggle**: Power users can flip Developer Mode ON to restore all 3 pinned tabs (`Settings | Plugins | Inspector`), QuickJS `.js` & `wasmi` `.wasm` sample installers, HTTPS Registry (`index.json`), and live Inspector lookups.
- **Smaller Builds & Single-ABI Patching**: Release profile tuned (`opt-level = "z"`, fat LTO, `panic = "abort"`) plus trimmed Cargo features (18 fewer crates in the Android tree), cutting `libytforge.so` to **`5.23 MiB` (`arm64-v8a`, `-22.75%`)** / **`6.03 MiB` (`x86_64`, `-17.41%`)** and `patches-0.3.0.mpp` to **`5.27 MiB` (`-15.84%`)**. Paired with [`scripts/patch-youtube.ps1`](scripts/patch-youtube.ps1), single-ABI APKs shrink to **`115.27 MiB` (`phone`, `-48.25%` vs v0.2.0 `222.75 MiB`)** and **`117.48 MiB` (`mumu`, `-47.26%`, MuMu App size `296 MB` vs `404 MB`)**.

## Documentation

- **Thai End-User Guide (PC + Android Morphe Manager)**: [`docs/PATCH_GUIDE_TH.md`](docs/PATCH_GUIDE_TH.md)
- **Live QA & Measurement Report**: [`docs/USER_QA_REPORT.md`](docs/USER_QA_REPORT.md)
- **1-Command Windows Patcher**: [`scripts/patch-youtube.ps1`](scripts/patch-youtube.ps1)

## Quick Patch (Recommended for Users)

Requires Java 21, `morphe-desktop-2.8.0-all.jar` at `F:\Dowload\Project\Tools\Morphe\`, a built `patches-0.3.0.mpp`, and a base APK (auto-checks `F:\Dowload\YouTube\YouTube-21.35.448-patches-2.6.0.apk`):

```powershell
# Android phone (arm64-v8a single-ABI)
.\scripts\patch-youtube.ps1 -Target phone

# MuMu Player (x86_64 single-ABI) + auto-install
.\scripts\patch-youtube.ps1 -Target mumu -Install

# Universal (keeps all ABIs — larger APK)
.\scripts\patch-youtube.ps1 -Target universal
```

> **Note:** `MorpheApp/morphe-patches v2.6.0` supports up to YouTube `21.35.448` (fails on `21.51.370` at `SearchResultsListBottomPaddingFingerprint`). `YTForge Rust Loader` patches both `21.51.370` and `app.morphe.android.youtube 21.35.448` cleanly. On **vivo OriginOS (V2352A)**, push the output APK to `/sdcard/Download/` and tap it in Files to install.  
> **Known v0.3.0 Caveat (`v0.3.1` follow-up):** If YouTube is already open, launching the App Shortcut delivers `ACTION_OPEN_SETTINGS` via `onNewIntent()`, which is not yet hooked (only `Application.onCreate()` is hooked). Cold-launch the shortcut (close YouTube first) or tap the floating pill inside the app.

## Architecture

- **`crates/ytforge-core`**: DeArrow (`SHA-256` prefix lookup), RYD (with 429 backoff), SponsorBlock (skip + non-skip actionTypes), bundled SQLite TTL cache, HTTPS + FIPS 180-4 SHA-256 plugin registry verifier (`index.json`, `runtime: "js" | "wasm"`), TH/EN localization, and JSON UI-op wire schema (`ui_wire`).
- **`crates/ytforge-runtime`**: Hybrid plugin sandbox combining **QuickJS (`rquickjs 0.15`)** for `.js` plugins and **WebAssembly (`wasmi 2.0`)** fuel-metered `.wasm` interpreter plugins (zero JIT / W^X — Android-safe) with shared capability gates (`http_public`, `storage`, `ui_toast`, `player_read`).
- **`crates/ytforge-loader`**: `libytforge.so` (`arm64-v8a` + `x86_64`) exposing JNI functions (including `nativeSetLanguage`) to `app.ytforge.bridge.YtForgeNative`.
- **`extensions/ytforge-bridge`**: Dependency-free Java DEX extension (`ytforge-bridge.mpe`) that loads `libytforge.so`, installs a localized App Shortcut (`YTForge`), supports `ACTION_OPEN_SETTINGS` and `ACTION_INSPECT_VIDEO`, manages the optional draggable floating mini-pill (no `SYSTEM_ALERT_WINDOW` permission), and renders Rust UI-op screens.
- **`patches`**: Morphe patch module (`software.morphe.patches 2.3.1`) injecting `libytforge.so` (`extractNativeLibs="true"`), merging `ytforge-bridge.mpe`, inserting `YtForgeBridge.init(this)` in `Application.onCreate()`, adding best-effort `settings_fragment_cairo.xml` entry, and offering optional `YTForge Safe Clone` (`default = false`).

## Build from Source

```powershell
.\scripts\build-all.ps1 -GenerateList
```

Outputs:
- `patches/src/main/resources/ytforge/lib/{arm64-v8a,x86_64}/libytforge.so`
- `patches/build/libs/patches-0.3.0.mpp`
- `patches-list.json`

## Manual `morphe-desktop` Command

```powershell
java -jar "F:\Dowload\Project\Tools\Morphe\morphe-desktop-2.8.0-all.jar" patch `
  -f `
  -p "patches\build\libs\patches-0.3.0.mpp" `
  --striplibs arm64-v8a `
  -o "dist\youtube-morphe-ytforge-arm64-v8a.apk" `
  "F:\Dowload\YouTube\YouTube-21.35.448-patches-2.6.0.apk"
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
