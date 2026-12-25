# YouTube Morphe Rust (`YTForge v0.6.0`)

All-in-one **Morphe Patch Source (`.mpp`)** combining **`MorpheApp/morphe-patches v2.7.0`** (GPL-3.0, incl. `GmsCore support`) + **Rust Native Loader (`libytforge.so`)** + **Hybrid Plugin Runtime (QuickJS `.js` + `wasmi 2.0` `.wasm`)** inspired by Sunbird's thin-patch / thick-runtime architecture.

Works as a **1-tap single patch source** right under **YouTube** in Morphe Manager (`https://github.com/BIOS007/YouTube-Morphe-Rust`) — delivering Morphe's ad-blocking/GmsCore/core mods plus YTForge's pooled Rust engine, SQLite TTL + **FTS5 full-text search** cache, **pure-Rust Stream Inspector / 4x Range Downloader / ISO-BMFF Remuxer**, DeArrow, Return YouTube Dislike, SponsorBlock, QuickJS + WebAssembly plugins, Share-sheet **YTForge Inspect**, and clean bilingual Settings UI.

> **Honest Scope Note:** In YouTube Morphe + YTForge, **only the YTForge companion engine** (Unified Async Fetcher + metrics, Stream Inspector/Downloader/MP4 Remuxer, DeArrow, RYD, SponsorBlock, FilterPipeline, opt-in localhost Loopback Filter Proxy, SQLite WAL/mmap TTL + FTS5 cache, QuickJS, `wasmi`, UI-wire) runs in Rust (`10–19 ms` warm-DB cold-process init; **`10 ms` median on MuMu `v0.6.0`**; `11 ms` on MuMu `v0.5.1` & `iQOO Z9 Turbo` Android `16`; `13 ms` on MuMu `v0.5.2`; `44 ms` post-update first boot on `v0.5.3`; `183 ms` first-run DB schema creation; instant SQLite cache hits). Roughly **95%** of the YouTube UI and player remains Google's Java/Kotlin + Litho + `libgoogle3.so`. If you want maximum size & RAM savings instead, see standalone **`RustForgeYT v1.2.0`** (`F:\Dowload\Project\YouTube-Rust-Client`: `7.94 MiB` APK, `112.3 MB PSS` RAM — **71.7% less** than official YouTube `21.51.370` at `397.5 MB PSS`).

## What's New in `v0.6.0` (Phase 4 — Deep Rust Optimization, Telemetry & Loopback Filter Proxy)

- **SQLite WAL/mmap Tuning & `CachePerfStats` (`crates/ytforge-core/src/cache.rs`, zero new crates)**: File-backed DB open now enables `busy_timeout = 3000ms`, `journal_mode = WAL`, `synchronous = NORMAL`, `temp_store = MEMORY`, `mmap_size = 64 MiB`, and `cache_size = -8000` (gracefully ignored on in-memory DBs or restricted filesystems). Added `CachePerfStats` (`wal_enabled`, `page_size`, `db_bytes`, `cache_entries`, `indexed_videos`) and `optimize()` (`PRAGMA optimize;`).
- **Tuned HTTP Pool & Lock-Free `FetcherMetrics` (`crates/ytforge-core/src/fetcher.rs`)**: Raised `pool_max_idle_per_host(8)`, `pool_idle_timeout(90s)`, `tcp_keepalive(30s)`, and `tcp_nodelay(true)` (existing `rustls-tls`, zero new deps). Tracks `total_requests`, `coalesced_hits`, `cache_hit_videos`, `network_fetches`, and `avg_latency_ms` via `AtomicU64`.
- **Opt-In Localhost Loopback Filter Proxy (`crates/ytforge-core/src/proxy.rs`, pure Rust / zero new crates)**: Binds strictly to `127.0.0.1:0` (default **OFF**, Developer Mode toggle, zero TLS MITM / zero cert-pinning or DRM bypass). Exposes `GET /health`, `GET /stats`, `POST /filter/json` (runs `FilterPipeline` + strips ANSI markers + drops 0ms skip segments), and SSRF-guarded `GET /proxy?url=` (`403` on loopback/private/`file://`, `X-YTForge-Proxy: loopback-v0.6.0`).
- **Developer Mode Telemetry & Coarse-Grained JNI (`ui_wire.rs`, `state.rs`, `lib.rs`, `YtForgeNative.java`)**: Simple Mode stays **100% jargon-free**; Developer Mode adds `Performance & Telemetry` (`Loopback Proxy`, `SQLite Engine`, `Fetcher Pool`, `Optimize SQLite` button). Added `nativeGetPerfStats()` and `nativeSetLoopbackProxy(boolean)` (**`16/16` JNI exports** verified via `llvm-nm -D` on `arm64-v8a` & `x86_64`).
- **Verified (`35/35` tests, lean `+1.14%` `.so`, live MuMu benchmark — see [`docs/BENCHMARK_v060.md`](docs/BENCHMARK_v060.md))**: `cargo test --workspace` **`35 passed; 0 failed`** (`ytforge-core`: `32`, `ytforge-runtime`: `3`); `arm64-v8a/libytforge.so` `5,734,336 B` (**`+63.4 KiB`** vs `v0.5.3`), `x86_64/libytforge.so` `6,631,816 B` (**`+80.5 KiB`**); combined `patches-0.6.0.mpp` `30,469,431 B` (`29.06 MiB`, `SHA256: D78B5020C083C10D38068F84A402D5AAFCFF47B2388212D9133CFE5B215A16A7`); `morphe-desktop 2.8.0` `21.35.448` **`144/144` (`failed=0`)** on both `x86_64` & `arm64-v8a`; MuMu live **Cold Start `1,470 ms` median (`-309 ms` / `-17.37%` vs `v0.5.3`)**, `init=10 ms`, `Native Heap alloc +190 KB`, `WAL` live, `Loopback Proxy` `/health` `200` / `/filter/json` `200` / `/proxy` SSRF `403`, `0` crashes.

## What's New in `v0.5.3` (Phase 3 Rust Offload — Pure-Rust Stream Inspector, Downloader & MP4 Remuxer)

- **Native Rust Stream Engine (`crates/ytforge-core/src/streams.rs`, zero new crates / zero FFmpeg)**:
  - **Stream Inspectors**: Parses InnerTube `streamingData` JSON (`formats` + `adaptiveFormats`, skipping ciphered/DRM entries without bypass), HLS `.m3u8` master/media playlists (with relative URL resolution), YouTube public URLs via `oEmbed`, and direct HTTP(S) `HEAD` / `Range: bytes=0-0` probes.
  - **Multi-Connection Range Downloader**: Downloads via up to **`4` parallel HTTP Range connections** (with automatic single-stream fallback when unsupported, atomic `.part` → final write, cancel flag, and live progress tracking).
  - **Pure-Rust ISO-BMFF (MP4/fMP4) Inspector & Remuxer**: Header-only `ftyp`/`moov`/`mvhd`/`trak`/`hdlr`/`mdat` inspection, fMP4 `init + moof/mdat` segment concatenation, and a two-track (`vide` + `soun`) MP4 remuxer rewriting `stco`/`co64` chunk offsets and `tkhd`/`mvhd` track IDs with **zero FFmpeg binary**.
- **Minimal Android Storage Bridge (`YtForgeStorage.java`, zero deps)**: Exports completed Rust downloads directly to **`Download/YTForge/`** via `MediaStore.Downloads` on Android 10+ (zero runtime storage permission needed).
- **Fixed `YtForgeShareActivity` Warm-Dispatch (`YtForgeShareActivity.java`, `YtForgeBridge.java`)**: Directly dispatches warm Share intents to the live `MainActivity` (avoiding Morphe `.morphe_black_1` activity-alias trampoline drops) and opens `Video Signal Inspector` immediately (`476 ms` measured on MuMu).
- **Coarse-Grained JNI (`lib.rs`, `YtForgeNative.java`)**: Added `nativeInspectStreams`, `nativeDownloadStream`, `nativeGetDownloadStatus`, and `nativeCancelDownload` (**`14/14` JNI exports** verified via `llvm-nm -D` on `arm64-v8a` & `x86_64`).
- **Verified (`29/29` tests, live MuMu E2E)**: `cargo test --workspace` **`29 passed; 0 failed`** (`ytforge-core`: `26`, `ytforge-runtime`: `3`); `arm64-v8a/libytforge.so` `5,669,440 B` (**`+94.5 KiB`** vs `v0.5.2`), `x86_64/libytforge.so` `6,549,384 B` (**`+109.0 KiB`**); combined `patches-0.5.3.mpp` `30,402,130 B` (`28.99 MiB`, `SHA256: 5a87f3aefcf1626b8df5a9d2aaf4a675af6ead1316b30e3f7f9254cc6563fc4c`); `morphe-desktop` `21.35.448` **`144/144` (`failed=0`, `32.4s`)**; live MuMu QA PASS (`Share → Inspect` **`476 ms`**, `Inspect Streams` `Range OK`, `4x Range` download **`MP4(isom) tracks=[vide+soun] 4.0s`**, `MediaStore` export **`/sdcard/Download/YTForge/ytforge_qa.mp4` `328,108 B`**, `0` crashes).

## What's New in `v0.5.2` (Phase 2 Rust Offload — SQLite FTS5 Search & Transcript Cache)

- **SQLite FTS5 Local Search & Transcript Cache (`crates/ytforge-core/src/cache.rs`)**: Added `video_history` + **`video_fts` FTS5 virtual table** (`tokenize = 'unicode61'`) using bundled `rusqlite 0.44` (**zero new crate dependencies**), indexing watched video IDs, original/DeArrow titles, channels, and optional transcripts with **BM25 ranking + `snippet()`** and automatic **`LIKE` fallback** for unspaced Thai/substring queries.
- **Retention, Size Caps & Auto-Indexing (`config.rs`, `state.rs`)**: Configurable `fts_max_entries` (default `500`) and `fts_retention_days` (default `90`) with automatic oldest-row eviction and non-empty field merge on upsert (every `lookup_video` and `lookup_videos_batch` enrichment auto-indexes cleanly without wiping saved transcripts/channels).
- **Inspector Search UI (`ui_wire.rs`, TH/EN)**: Simple Mode shows a jargon-free **"Search Saved Videos" / "ค้นหาคลิปที่เคยดู"** card; Developer Mode adds **"SQLite FTS5 History & Transcript Search"** with live `Indexed Videos / Transcripts` counter, `FTS5` badge, keyword search (`blank = recent`), and `Clear Search Index (FTS5)` button.
- **Coarse-Grained JNI (`lib.rs`, `YtForgeNative.java`)**: Exported `nativeSearchIndex(String, int)` (`searchIndexSafe`) and `nativeIndexVideoMetadata(String)` (`indexVideoMetadataSafe`) — total **`10/10` JNI exports** verified via `llvm-nm -D` on `arm64-v8a` and `x86_64`.
- **Verified (`25/25` tests, lean `+26.0 KiB` delta, live MuMu QA)**: `cargo test --workspace` **`25 passed; 0 failed`** (`ytforge-core`: `22`, `ytforge-runtime`: `3`); `arm64-v8a/libytforge.so` `5,572,672 B` (`+26.0 KiB` vs `v0.5.1`), `x86_64/libytforge.so` `6,437,768 B` (`+33.0 KiB`); combined `patches-0.5.2.mpp` `30,293,047 B` (`28.89 MiB`, `sha256:64c427f13d64ba134d9b055658a5ced473119c4f26a23de7498c8f62f9a6597e`); `morphe-desktop` `21.35.448` **`144/144` (`failed=0`, `31.3s`)**; MuMu live QA PASS (`init=13 ms`, auto-indexed `aqz-KE-bpKQ` → `1 / 0 (cap 500, 90d)`, keyword `"Bunny"` returned **`• Big Buck Bunny (2008) [60fps 4K] (aqz-KE-bpKQ)`** via `[FTS5]`, `0` crashes).

## What's New in `v0.5.1` (Phase 1 Rust Offload)

- **Unified Async Fetcher (`crates/ytforge-core/src/fetcher.rs`)**: Single shared `reqwest::Client` connection pool (`pool_max_idle_per_host=6`, idle `60s`, TCP keepalive `30s`) running DeArrow + RYD + SponsorBlock concurrently, with **in-flight request coalescing**, per-source timeouts (`4s`/`5s`/`5s`), and **429/transient backoff** across all three sources.
- **Coarse-Grained Batched JNI (`nativeLookupVideosBatch`)**: Accepts a JSON array (or comma/newline list) of video IDs/URLs, deduplicates and enriches concurrently via `JoinSet`, and returns a compact serialized JSON payload (fail-open `YtForgeNative.lookupVideosBatchSafe`).
- **Extensible Metadata Filter Pipeline (`crates/ytforge-core/src/pipeline.rs`)**: Pluggable `MetadataFilter` trait + `SanitizeMetadataFilter` behind a bilingual Developer Mode toggle (`Metadata Filter Pipeline`) ready for future InnerTube/local-proxy filtering without changing Java bridge signatures.
- **All-in-One Combined `.mpp` (`v0.5.0` → `v0.5.2`, `scripts/build-combined-mpp.ps1`)**: Merges `MorpheApp/morphe-patches v2.7.0` + `YTForge` into one `.mpp` (`merged classes.dex: 1`) so Morphe Manager patches `YouTube` in 1 tap (`144/144`, `failed=0`).

## Repository Visibility (Public)

`https://github.com/BIOS007/YouTube-Morphe-Rust` is **`PUBLIC`**!
- **Android Morphe Manager (1-Tap All-in-One)**: Add GitHub source `https://github.com/BIOS007/YouTube-Morphe-Rust` → go to **Apps → YouTube** → pick **YTForge Rust Loader Patches (`v0.6.0`)** → **Patch**!
- **ไทย (ย่อ)**: Repo เปิดเป็น **Public** แล้ว! ใส่ลิงก์ `https://github.com/BIOS007/YouTube-Morphe-Rust` ใน **Morphe Manager → Sources** แล้วเลือกแพตช์ **`YouTube`** ด้วยแหล่ง **`YTForge Rust Loader Patches` (`0.6.0`)** รอบเดียวจบเลย (รวม `Morphe v2.7.0` + `GmsCore support` + `YTForge` ไว้ในไฟล์เดียวแล้ว!)

## Highlights from `v0.3.0`

- **Simple Mode by Default**: Friendly, jargon-free single Settings screen with auto-detected **Thai / English (`Auto / ไทย / English`)**, Clear Cache with plain item count, and clean toggles for DeArrow, Dislikes (RYD), and SponsorBlock.
- **Floating Quick Button OFF by Default**: No floating pill covering YouTube thumbnails on first launch; toggle it anytime from YTForge Settings (or open YTForge via the App Shortcut / YouTube Settings menu).
- **Developer Mode Toggle**: Power users can flip Developer Mode ON to restore all 3 pinned tabs (`Settings | Plugins | Inspector`), QuickJS `.js` & `wasmi` `.wasm` sample installers, HTTPS Registry (`index.json`), and live Inspector lookups.
- **Smaller Builds & Single-ABI Patching**: Release profile tuned (`opt-level = "z"`, fat LTO, `panic = "abort"`) plus trimmed Cargo features (18 fewer crates in the Android tree), cutting `libytforge.so` to **`5.23 MiB` (`arm64-v8a`, `-22.75%`)** / **`6.03 MiB` (`x86_64`, `-17.41%`)** and `patches-0.3.0.mpp` to **`5.27 MiB` (`-15.84%`)**. Paired with [`scripts/patch-youtube.ps1`](scripts/patch-youtube.ps1), single-ABI APKs shrink to **`115.27 MiB` (`phone`, `-48.25%` vs v0.2.0 `222.75 MiB`)** and **`117.48 MiB` (`mumu`, `-47.26%`, MuMu App size `296 MB` vs `404 MB`)**.

## Documentation

- **`v0.6.0` Benchmark & Live QA Report (vs `v0.5.3` & Stock `21.51.370`)**: [`docs/BENCHMARK_v060.md`](docs/BENCHMARK_v060.md)
- **Thai End-User Guide (PC + Android Morphe Manager)**: [`docs/PATCH_GUIDE_TH.md`](docs/PATCH_GUIDE_TH.md)
- **Live QA & Measurement Report**: [`docs/USER_QA_REPORT.md`](docs/USER_QA_REPORT.md)
- **1-Command Windows Patcher**: [`scripts/patch-youtube.ps1`](scripts/patch-youtube.ps1)

## Quick Patch (Recommended for Users)

Requires Java 21, `morphe-desktop-2.8.0-all.jar` at `F:\Dowload\Project\Tools\Morphe\`, a built `patches-0.6.0.mpp` (or `patches-0.6.0-combined.mpp`), and a base APK (auto-checks `F:\Dowload\YouTube\YouTube-21.35.448-patches-2.6.0.apk`):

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

- **`crates/ytforge-core`**: Unified async fetcher + connection pool & atomic metrics (`fetcher.rs`), metadata filter pipeline (`pipeline.rs`), **opt-in localhost Loopback Filter Proxy with SSRF guard (`proxy.rs`)**, **pure-Rust stream inspector / 4x Range downloader / ISO-BMFF MP4 & fMP4 remuxer (`streams.rs`)**, DeArrow (`SHA-256` prefix lookup), RYD (with 429 backoff), SponsorBlock (skip + non-skip actionTypes + 429 backoff), bundled SQLite WAL/mmap TTL + **FTS5 full-text search & transcript cache (`cache.rs`)**, HTTPS + FIPS 180-4 SHA-256 plugin registry verifier (`index.json`, `runtime: "js" | "wasm"`), TH/EN localization, and JSON UI-op wire schema (`ui_wire`).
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
- `patches/build/libs/patches-0.6.0.mpp`
- `patches-list.json`

To produce the All-in-One Morphe Manager bundle (`Morphe v2.7.0` + `YTForge v0.6.0`):

```powershell
.\scripts\build-combined-mpp.ps1 -YtForgeMpp "patches\build\libs\patches-0.6.0.mpp" -OutMpp "patches\build\libs\patches-0.6.0-combined.mpp" -ManifestVersion "0.6.0"
```

## Manual `morphe-desktop` Command

```powershell
java -jar "F:\Dowload\Project\Tools\Morphe\morphe-desktop-2.8.0-all.jar" patch `
  -f `
  -p "patches\build\libs\patches-0.6.0-combined.mpp" `
  --striplibs arm64-v8a `
  -o "dist\youtube-morphe-ytforge-arm64-v8a.apk" `
  "F:\Dowload\morphe-data\original-apks\com.google.android.youtube-21.35.448.apk"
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
