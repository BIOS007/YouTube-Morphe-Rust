# YouTube Morphe Rust (`YTForge v0.3.1`)

Companion **Morphe Patch Source (`.mpp`)** + **Rust Native Loader (`libytforge.so`)** + **Hybrid Plugin Runtime (QuickJS `.js` + `wasmi 2.0` `.wasm`)** inspired by Sunbird's thin-patch / thick-runtime architecture.

Pairs cleanly alongside **`MorpheApp/morphe-patches`** (official Morphe handles ads, GmsCore, and core YouTube mods up to `21.35.448`; `YTForge` adds the Rust companion engine, SQLite cache, DeArrow, Return YouTube Dislike, SponsorBlock, QuickJS + WebAssembly plugins, and a clean Rust-driven Settings UI).

> **Honest Scope Note:** In YouTube Morphe + YTForge, **only the YTForge companion engine** (DeArrow, RYD, SponsorBlock, SQLite cache, QuickJS, `wasmi`, UI-wire) runs in Rust (`10–19 ms` warm-DB cold-process init; `183 ms` first-run DB schema creation; instant SQLite cache hits). Roughly **95%** of the YouTube UI and player remains Google's Java/Kotlin + Litho + `libgoogle3.so`. If you want maximum size & RAM savings instead, see standalone **`RustForgeYT v1.2.0`** (`F:\Dowload\Project\YouTube-Rust-Client`: `7.94 MiB` APK, `112.3 MB PSS` RAM — **71.7% less** than official YouTube `21.51.370` at `397.5 MB PSS`).

## What's New in `v0.3.1`

- **Fixed Warm-App `onNewIntent()` Shortcut**: `YtForgeLoaderPatch.kt` now hooks `MainActivity.onNewIntent(Intent)` alongside `Application.onCreate()` and forwards intents to `YtForgeBridge.onNewIntent(activity, intent)`, so `app.ytforge.ACTION_OPEN_SETTINGS` opens YTForge even while YouTube is already open in the foreground/background.
- **Private GitHub Release Metadata**: Updated `patches-bundle.json` (`created_at`, `download_url`, `version: "0.3.1"`) and `plugins/index.json` raw URLs for `https://github.com/BIOS007/YouTube-Morphe-Rust` (**Private** repository).
- **Verified `v0.3.1` Release & Artifacts**: Private repo [`BIOS007/YouTube-Morphe-Rust`](https://github.com/BIOS007/YouTube-Morphe-Rust) • Release [`v0.3.1`](https://github.com/BIOS007/YouTube-Morphe-Rust/releases/tag/v0.3.1) • `patches-0.3.1.mpp` **`5,544,438 B` (`5.29 MiB`, `-15.56%` vs v0.2.0)** `SHA-256: ccf6881185e6d3581eff2c422c0088c1ca1ccb3f6901195481e97f6feb01dc27` • `arm64-v8a/libytforge.so` **`5.23 MiB`** (`5,479,488 B`) / `x86_64/libytforge.so` **`6.03 MiB`** (`6,321,032 B`) • Single-ABI APKs: `phone` **`115.28 MiB`** (`-48.25%` vs v0.2.0) / `mumu` **`117.49 MiB`** (`-47.26%`) • Live MuMu QA **PASSED** (warm `onNewIntent()` popup **PASS**, `settings_fragment_cairo.xml` `YTForge Settings & Plugins` visible & tap **PASS** after fixing `Shell$HomeActivity` trampoline drop, `0` crashes, `0` Simple Mode jargon leaks).

## Repository Visibility (Private)

`https://github.com/BIOS007/YouTube-Morphe-Rust` is a **Private** repository (only **`BIOS007`** can access).
- **Android Morphe Manager**: Log in as `BIOS007`, download **`patches-0.3.1.mpp`** from GitHub Releases, and import it locally (**Local Import**). Do not select `-javadoc.mpp` or `-sources.mpp`.
- **1-Tap Auto-Update (Optional Later)**: Switch repository visibility from **Private → Public** in GitHub Settings if you later want Morphe Manager URL auto-updates and unauthenticated `raw.githubusercontent.com` plugin registry fetches.
- **ไทย (ย่อ)**: Repo นี้เป็น **Private** (เข้าถึงได้เฉพาะบัญชี `BIOS007`) บนมือถือให้โหลด `patches-0.3.1.mpp` จาก GitHub Releases แล้วนำเข้าแบบ Local ใน Morphe Manager หากอยากใช้ลิงก์อัปเดตอัตโนมัติในอนาคตค่อยเปลี่ยนเป็น Public ภายหลัง

## Highlights from `v0.3.0`

- **Simple Mode by Default**: Friendly, jargon-free single Settings screen with auto-detected **Thai / English (`Auto / ไทย / English`)**, Clear Cache with plain item count, and clean toggles for DeArrow, Dislikes (RYD), and SponsorBlock.
- **Floating Quick Button OFF by Default**: No floating pill covering YouTube thumbnails on first launch; toggle it anytime from YTForge Settings (or open YTForge via the App Shortcut / YouTube Settings menu).
- **Developer Mode Toggle**: Power users can flip Developer Mode ON to restore all 3 pinned tabs (`Settings | Plugins | Inspector`), QuickJS `.js` & `wasmi` `.wasm` sample installers, HTTPS Registry (`index.json`), and live Inspector lookups.
- **Smaller Builds & Single-ABI Patching**: Release profile tuned (`opt-level = "z"`, fat LTO, `panic = "abort"`) plus trimmed Cargo features (18 fewer crates in the Android tree), cutting `libytforge.so` to **`5.23 MiB` (`arm64-v8a`, `-22.75%`)** / **`6.03 MiB` (`x86_64`, `-17.41%`)** and `patches-0.3.0.mpp` to **`5.27 MiB` (`-15.84%`)**. Paired with [`scripts/patch-youtube.ps1`](scripts/patch-youtube.ps1), single-ABI APKs shrink to **`115.27 MiB` (`phone`, `-48.25%` vs v0.2.0 `222.75 MiB`)** and **`117.48 MiB` (`mumu`, `-47.26%`, MuMu App size `296 MB` vs `404 MB`)**.

## Documentation

- **Thai End-User Guide (PC + Android Morphe Manager)**: [`docs/PATCH_GUIDE_TH.md`](docs/PATCH_GUIDE_TH.md)
- **Live QA & Measurement Report**: [`docs/USER_QA_REPORT.md`](docs/USER_QA_REPORT.md)
- **1-Command Windows Patcher**: [`scripts/patch-youtube.ps1`](scripts/patch-youtube.ps1)

## Quick Patch (Recommended for Users)

Requires Java 21, `morphe-desktop-2.8.0-all.jar` at `F:\Dowload\Project\Tools\Morphe\`, a built `patches-0.3.1.mpp`, and a base APK (auto-checks `F:\Dowload\YouTube\YouTube-21.35.448-patches-2.6.0.apk`):

```powershell
# Android phone (arm64-v8a single-ABI; supports .apk, .apkm, .apks, .xapk)
.\scripts\patch-youtube.ps1 -Target phone

# Patch an .apkm bundle directly and push to OriginOS /sdcard/Download/
.\scripts\patch-youtube.ps1 -ApkPath "F:\Dowload\YouTube\youtube-21.51.370.apkm" -Target phone -PushOnly

# Pull installed YouTube directly from device via ADB, patch, and push back
.\scripts\patch-youtube.ps1 -PullFromDevice -Target phone -PushOnly

# Auto-watch F:\Dowload\YouTube\ for new APK/APKM/APKS/XAPK releases
.\scripts\watch-and-patch.ps1 -Target phone

# MuMu Player (x86_64 single-ABI) + auto-install
.\scripts\patch-youtube.ps1 -Target mumu -Install

# Universal (keeps all ABIs — larger APK)
.\scripts\patch-youtube.ps1 -Target universal
```

> **Note:** `MorpheApp/morphe-patches` **stable `v2.6.0`** supports up to YouTube `21.35.448`; **pre-release `v2.7.0-dev.10`** (`--prerelease`) patches `21.51.370` cleanly alongside `YTForge v0.3.1` (`145` applied, `0` failed; verified on MuMu `init=17 ms` and `libytforge.so v0.3.1` `init=11 ms` on `iQOO Z9 Turbo` Android `16`).
> **CRITICAL WARNING:** Do **NOT** patch standalone `com.google.android.youtube` with `YTForge` alone (without `MorpheApp/morphe-patches` / `GmsCore support`) — GMS kills the app with `FATAL EXCEPTION: DG / PackageVerificationRslt: not allowed`. `scripts/patch-youtube.ps1` now auto-detects stock `com.google.android.youtube`, stacks `MorpheApp/morphe-patches` (auto `--prerelease` for `> 21.35.448`), supports **`.apk`, `.apkm`, `.apks`, `.xapk`**, `-PullFromDevice`, and `-PushOnly` (for vivo/iQOO OriginOS).
> **Auto-Watch Patcher:** Run `.\scripts\watch-and-patch.ps1 -Target phone` (or `-Once`) to automatically patch newly dropped `.apk/.apkm/.apks/.xapk` files in `F:\Dowload\YouTube\` without duplicates (SHA-256 state).  
> **Fixed in `v0.3.1`:** Warm-app `ACTION_OPEN_SETTINGS` delivery is hooked via `MainActivity.onNewIntent()`, and the `Shell$HomeActivity` trampoline drop on YouTube Settings tap is fixed — both verified **PASS** live on MuMu (`0` crashes; see [`docs/USER_QA_REPORT.md`](docs/USER_QA_REPORT.md)).

## Architecture

- **`crates/ytforge-core`**: DeArrow (`SHA-256` prefix lookup), RYD (with 429 backoff), SponsorBlock (skip + non-skip actionTypes), bundled SQLite TTL cache, HTTPS + FIPS 180-4 SHA-256 plugin registry verifier (`index.json`, `runtime: "js" | "wasm"`), TH/EN localization, and JSON UI-op wire schema (`ui_wire`).
- **`crates/ytforge-runtime`**: Hybrid plugin sandbox combining **QuickJS (`rquickjs 0.15`)** for `.js` plugins and **WebAssembly (`wasmi 2.0`)** fuel-metered `.wasm` interpreter plugins (zero JIT / W^X — Android-safe) with shared capability gates (`http_public`, `storage`, `ui_toast`, `player_read`).
- **`crates/ytforge-loader`**: `libytforge.so` (`arm64-v8a` + `x86_64`) exposing JNI functions (including `nativeSetLanguage`) to `app.ytforge.bridge.YtForgeNative`.
- **`extensions/ytforge-bridge`**: Dependency-free Java DEX extension (`ytforge-bridge.mpe`) that loads `libytforge.so`, installs a localized App Shortcut (`YTForge`), supports `ACTION_OPEN_SETTINGS` and `ACTION_INSPECT_VIDEO`, manages the optional draggable floating mini-pill (no `SYSTEM_ALERT_WINDOW` permission), and renders Rust UI-op screens.
- **`patches`**: Morphe patch module (`software.morphe.patches 2.3.1`) injecting `libytforge.so` (`extractNativeLibs="true"`), merging `ytforge-bridge.mpe`, inserting `YtForgeBridge.init(this)` in `Application.onCreate()` and `YtForgeBridge.onNewIntent(this, intent)` in `MainActivity.onNewIntent()`, adding best-effort `settings_fragment_cairo.xml` entry, and offering optional `YTForge Safe Clone` (`default = false`).

## Build from Source

```powershell
.\scripts\build-all.ps1 -GenerateList
```

Outputs:
- `patches/src/main/resources/ytforge/lib/{arm64-v8a,x86_64}/libytforge.so`
- `patches/build/libs/patches-0.3.1.mpp`
- `patches-list.json`

## Manual `morphe-desktop` Command

```powershell
java -jar "F:\Dowload\Project\Tools\Morphe\morphe-desktop-2.8.0-all.jar" patch `
  -f `
  -p "patches\build\libs\patches-0.3.1.mpp" `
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
