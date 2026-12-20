# YTForge v0.3.0 — User QA & Measurement Report

> **Status**: `PASSED — VERIFIED LIVE ON MUMU (2026-12-21)` (0 test failures, 0 YTForge crashes, 0 Simple Mode jargon leaks; see Section 6 for known `v0.3.1` caveats)

---

## 1. Reference Baselines (Verified Earlier)

| Build / App | APK Size | Native Libs / Breakdown | MuMu Storage (`App / Data / Total`) | RAM (`TOTAL PSS`) |
| --- | ---: | --- | --- | ---: |
| **YouTube Morphe + YTForge v0.2.0** (Universal, 4 ABIs) | `222.75 MiB` | `144.57 MiB` total (`x86_64` `39.91`, `x86` `37.95`, `arm64-v8a` `37.64`, `armeabi-v7a` `29.07 MiB`); `extractNativeLibs=true` extracted `94.48 MiB` on `x86_64` | `404 MB` / `199 MB` / `606 MB` | — |
| **Official YouTube `21.51.370`** | — | — | — | `397.5 MB` |
| **RustForgeYT v1.2.0** (`F:\Dowload\Project\YouTube-Rust-Client`) | `7.94 MiB` | `arm64-v8a` standalone Compose + Rust | — | `112.3 MB` *(71.7% less vs official)* |

**v0.2.0 Native Artifact Baseline:**
- `libytforge.so` (`arm64-v8a`): `7,093,088` bytes
- `libytforge.so` (`x86_64`): `7,653,248` bytes
- `patches-0.2.0.mpp`: `6,566,018` bytes

---

## 2. Unit Tests & Build Artifacts (`v0.3.0`)

### `cargo test --workspace`
- **Result**: **20 passed, 0 failed** (`ytforge-core`: 17, `ytforge-runtime`: 3, `ytforge-loader`: 0)
- **Simple Mode test (no jargon, empty tabs)**: PASSED (`simple_mode_english_hides_tabs_and_jargon`, `simple_mode_thai_hides_tabs_and_jargon`, `simple_mode_inspector_stays_clean_with_back_button`)
- **Developer Mode test (3 tabs)**: PASSED (`developer_mode_exposes_three_tabs_and_full_diagnostics_in_en_and_th`)
- **TH / EN localization & config upgrade tests**: PASSED (`resolves_language_from_preference_and_device_locale`, `defaults_are_friendly_for_new_users`, `upgrades_v020_settings_json_cleanly`)

### Built Artifacts (`.\scripts\build-all.ps1 -GenerateList`)

| Artifact | v0.2.0 Size (bytes) | v0.3.0 Size (bytes / MiB) | Delta vs v0.2.0 | SHA-256 |
| --- | ---: | ---: | ---: | --- |
| `libytforge.so` (`arm64-v8a`) | `7,093,088` | `5,479,360` (`5.23 MiB`) | **`-1,613,728 B` (`-22.75%`)** | `7f29969a92952abe01716566d37edeaca7b522e963eed90175d346b5eb0cdbe5` |
| `libytforge.so` (`x86_64`) | `7,653,248` | `6,321,032` (`6.03 MiB`) | **`-1,332,216 B` (`-17.41%`)** | `5b54f896613c32bb5203d89a03037c9717d81920ebd107062d6a189e10893372` |
| `patches-0.3.0.mpp` | `6,566,018` | `5,526,000` (`5.27 MiB`) | **`-1,040,018 B` (`-15.84%`)** | `0f5e78290eb3f682123a1283290287e8036e45f66ba01384af87f89721e15e68` |

- `patches-list.json`: `3,754` bytes, `"version": "0.3.0"`

### Binary Audit (`rz-bin`)
- `rz-bin -l` `DT_NEEDED` (both ABIs): **PASS** — `libdl.so`, `libm.so`, `libc.so` only
- `rz-bin -E` JNI exports (both ABIs): **PASS** — all 7 JNI exports present including `Java_app_ytforge_bridge_YtForgeNative_nativeSetLanguage`

---

## 3. One-Command Patcher Results (`scripts\patch-youtube.ps1`)

Input base APK: `F:\Dowload\YouTube\YouTube-21.35.448-patches-2.6.0.apk` (`216.10 MiB` / `226,592,255` bytes)

| Target | Output File | Output Size (MiB / bytes) | % Saved vs `222.75 MiB` (vs Input) | Patch Time | ZIP `lib/` ABIs Confirmed | SHA-256 |
| --- | --- | ---: | ---: | ---: | --- | --- |
| `-Target phone` (`arm64-v8a`) | `YouTube-21.35.448-ytforge-0.3.0-arm64-v8a.apk` | **`115.27 MiB`** (`120,873,782`) | **`-48.25%`** (`-46.66%` vs input) | `6.7 s` | `[arm64-v8a]` ONLY (`80.65 MiB` uncomp / `37.11 MiB` comp; `libytforge.so` `2,801,046 B` comp) | `8d5ce8084b7c60be995ab359b7bdcc509bbc7cfc37dbef25056c9fdc3a937938` |
| `-Target mumu` (`x86_64`) | `YouTube-21.35.448-ytforge-0.3.0-x86_64.apk` | **`117.48 MiB`** (`123,187,902`) | **`-47.26%`** (`-45.63%` vs input) | `6.8 s` | `[x86_64]` ONLY (`93.21 MiB` uncomp / `39.32 MiB` comp; `libytforge.so` `2,975,319 B` comp) | `c41acf86c292a48b1d772afc8ab965e8a6fcc7c054d0bc387535bda73aa1385d` |

---

## 4. Live MuMu Runtime Verification (`127.0.0.1:16416`)

Device: `ASUS_AI2205_A`, `x86_64`, `1280x720`, locale `en-US`, clean install (`/data/app/.../base.apk` `117M`, `lib/x86_64` `93M`).

| Metric | v0.2.0 Baseline | v0.3.0 Measured | Notes |
| --- | --- | --- | --- |
| Logcat `YTForge` banner | — | `libytforge.so v0.3.0 init=true abi=x86_64 host=21.35.448 lang=en` | Clean load + locale detected |
| Cold launch `YTForge` init time | `10–12 ms` | **`10 ms`, `19 ms`, `10 ms`** (warm-DB cold process) | First-run DB schema creation `183 ms` (secondary process `9 ms`); Android `COLD TotalTime: 2065 ms` |
| `FATAL EXCEPTION` / `UnsatisfiedLinkError` | None | **`0`** in `app.morphe.android.youtube` | Only unrelated preinstalled IME (`com.sohu.inputmethod.sogou.chuizi`) NPE in crash buffer |
| MuMu Storage — App size | `404 MB` | **`296 MB`** | **`-108 MB` (`-26.7%`)** |
| MuMu Storage — User data | `199 MB` | **`4.29 MB`** | Cache `3.58 MB` |
| MuMu Storage — Total | `606 MB` | **`304 MB`** | **`-302 MB` (`-49.8%`)** |
| `dumpsys meminfo` `TOTAL PSS` | — | **`405.1 MiB`** (`414,776 KB`) MicroG dialog / **`436.7 MiB`** (`447,176 KB`) Home feed | Google YouTube UI/player still ~95% of footprint |
| `dumpsys meminfo` `TOTAL RSS` | — | **`597.0 MiB`** (`611,344 KB`) MicroG dialog / **`605.8 MiB`** (`620,288 KB`) Home feed | Matches YouTube host architecture |

---

## 5. End-User UX Verification Checklist

- [x] **First launch Home screen**: floating pill is **OFF by default** (thumbnails unobstructed)
- [x] **Dynamic App Shortcut**: `dumpsys shortcut` verified `YTForge` / `YTForge Settings` (`ACTION_OPEN_SETTINGS`)
- [x] **Simple Mode EN & TH UI**: no tab bar, **0 jargon leaks** (scanned 13 technical terms across 4 XML dumps → `[]`), plain toggles, 3-pill language switcher (`Auto`/`อัตโนมัติ`, `ไทย`, `English`) + Thai toast `เปลี่ยนภาษาเป็นภาษาไทยแล้ว`, Clear Cached Data, Developer Mode toggle
- [x] **Floating Quick Button toggle**: ON shows draggable `YTForge` pill at `[24,210][116,251]` (tap reopens YTForge); OFF hides pill + toast `ซ่อนปุ่มลัดลอยแล้ว`
- [x] **Developer Mode toggle**: ON reveals all 3 pinned tabs (`Settings | Plugins | Inspector`) and full diagnostics (`Host App: 21.35.448`, `Native ABI: x86_64`, `SQLite Cache: 5 fresh / 5 total entries`, `Hybrid Plugins: 2 loaded (QuickJS + wasmi)`)
- [x] **Plugins & Inspector (`aqz-KE-bpKQ`)**:
  - Installed `[JS] Hello Video Info v0.1.0` and `[WASM] WASM Video Counter v0.2.0`
  - **Run #1**: `[LIVE OK]` — DeArrow `Big Buck Bunny (2008) [60fps 4K]`, RYD `111036 likes / 18776 dislikes (85.5% like)`, SponsorBlock `1 segment(s) • outro [skip] 494.6s – 618.7s`, `[hello-video-info] Plugin #1`, `[wasm-video-counter] WASM count=#1`
  - **Run #2**: `[CACHE HIT]` — `SQLite Cache Hits: dearrow, ryd, sponsorblock`, `[hello-video-info] Plugin #2`, `[wasm-video-counter] WASM count=#2`
- [x] **Clear SQLite Cache**: `Cleared 5 cached row(s)` → `0 fresh / 0 total entries`
- [x] **Post-QA cleanup**: Reset MuMu back to clean defaults (`Auto`, Simple Mode, floating pill OFF)

---

## 6. Compatibility, Scope Notes & Known `v0.3.1` Caveats

- `MorpheApp/morphe-patches v2.6.0` supports up to YouTube `21.35.448` (fails on `21.51.370` at `SearchResultsListBottomPaddingFingerprint`).
- `YTForge Rust Loader` patches both `21.51.370` and `app.morphe.android.youtube 21.35.448` cleanly.
- Honest Rust scope: only the YTForge companion engine is Rust; ~95% of the YouTube UI/player remains Google Java/Kotlin + Litho + `libgoogle3.so`.
- **Known Caveat (`v0.3.1`) — Warm `onNewIntent()`**: When YouTube is **already running**, sending `app.ytforge.ACTION_OPEN_SETTINGS` to `.morphe_black_1` delivers the intent to the existing top-most instance (`onNewIntent()`), and `YtForgeLoaderPatch.kt` currently only hooks `Application.onCreate()` (no `MainActivity.onNewIntent()` hook). Cold-launching the App Shortcut or tapping the floating pill works reliably; force-close YouTube first when reusing the shortcut on an already-open session.
- **Not Live-Tested in v0.3.0**: The `res/xml/settings_fragment_cairo.xml` Settings entry was not live-tapped during this MuMu QA pass.

---

## 7. Screenshots

| # | Screenshot Path | Description |
| --- | --- | --- |
| 1 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\01_home_clean.png` | Home screen clean with floating pill OFF |
| 2 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\02_storage_settings.png` | MuMu Storage showing 296 MB app size |
| 3 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\03_simple_mode_en.png` | Simple Mode EN top toggles, no tabs |
| 4 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\03b_simple_mode_en_bottom.png` | Simple Mode EN language, cache, dev mode |
| 5 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\04_simple_mode_th_top.png` | Simple Mode TH top toggles, no jargon |
| 6 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\04_simple_mode_th_bottom.png` | Simple Mode TH language switch toast shown |
| 7 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\05_pill_on.png` | Floating Quick Button ON over home feed |
| 8 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\06_pill_off.png` | Floating Quick Button OFF with Thai toast |
| 9 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\07_dev_settings.png` | Developer Mode ON showing three pinned tabs |
| 10 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\08_dev_plugins_installed.png` | Sample JS and WASM plugins installed |
| 11 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\09_dev_inspector_live.png` | Inspector LIVE OK with JS and WASM #1 |
| 12 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\10_dev_inspector_cache.png` | Inspector CACHE HIT with JS and WASM #2 |
| 13 | `C:\Users\Bi\.gemini\antigravity\brain\93799541-b01f-4bbe-a7eb-7501d885ccfa\11_dev_settings_diagnostics.png` | Developer Mode SQLite cache diagnostics card |
