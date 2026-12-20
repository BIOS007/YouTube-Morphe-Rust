# YTForge v0.3.1 — User QA & Measurement Report

> **Status**: **PASSED** — Verified live on MuMu (`127.0.0.1:16416`, `2026-12-21`): `20/20` unit tests, `rz-bin` ELF/JNI audit, single-ABI `phone`/`mumu` + clean `21.51.370` patching, warm `onNewIntent()` shortcut popup, `settings_fragment_cairo.xml` live tap (after fixing `Shell$HomeActivity` trampoline drop), and Private GitHub repo/release `BIOS007/YouTube-Morphe-Rust` `v0.3.1`.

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

## 2. Unit Tests & Build Artifacts (`v0.3.1`)

### `cargo test --workspace`
- **v0.3.1 Result**: **20 passed, 0 failed** (`ytforge-core`: 17, `ytforge-runtime`: 3, `ytforge-loader`: 0) — Simple Mode EN/TH jargon-free checks, Developer Mode 3 tabs, TH/EN localization, and v0.2.0 config upgrade all passed.
- *Prior v0.3.0 baseline*: **20 passed, 0 failed** (`ytforge-core`: 17, `ytforge-runtime`: 3, `ytforge-loader`: 0) — Simple Mode EN/TH jargon-free checks, Developer Mode 3 tabs, TH/EN localization, and v0.2.0 config upgrade all passed.

### Built Artifacts (`.\scripts\build-all.ps1 -GenerateList`)

| Artifact | v0.2.0 Size (bytes) | v0.3.1 Size (bytes / MiB) | Delta vs v0.2.0 | SHA-256 |
| --- | ---: | ---: | ---: | --- |
| `libytforge.so` (`arm64-v8a`) | `7,093,088` | `5,479,488` (`5.23 MiB`) | **`-1,613,600 B` (`-22.75%`)** | `cc7eb36de6ba07b6fff4b9393e0a72c3a55f103e3bd76fdc0236f3246493e9e6` |
| `libytforge.so` (`x86_64`) | `7,653,248` | `6,321,032` (`6.03 MiB`) | **`-1,332,216 B` (`-17.41%`)** | `e943d025696e1181217dbf9e6ed7733f775b91042b2bbc98cec054c9e44626b8` |
| `patches-0.3.1.mpp` | `6,566,018` | `5,544,438` (`5.29 MiB`) | **`-1,021,580 B` (`-15.56%`)** | `ccf6881185e6d3581eff2c422c0088c1ca1ccb3f6901195481e97f6feb01dc27` |

- `patches-list.json`: `3,754` bytes, `"version": "0.3.1"` | SHA-256 `881b84ca041c0d32e6d6c7a95eff506056a866ec92cf9cc80d477eded71fc83e`
- `patches-bundle.json`: `381` bytes, `"version": "0.3.1"` | SHA-256 `9a8cda17f5ab1bb5e47b40bcbaa8344be4d1fa17a71f5ff1974298852b0760cf`

*Prior v0.3.0 Artifact Baseline:*

| Artifact | v0.2.0 Size (bytes) | v0.3.0 Size (bytes / MiB) | Delta vs v0.2.0 | SHA-256 |
| --- | ---: | ---: | ---: | --- |
| `libytforge.so` (`arm64-v8a`) | `7,093,088` | `5,479,360` (`5.23 MiB`) | **`-1,613,728 B` (`-22.75%`)** | `7f29969a92952abe01716566d37edeaca7b522e963eed90175d346b5eb0cdbe5` |
| `libytforge.so` (`x86_64`) | `7,653,248` | `6,321,032` (`6.03 MiB`) | **`-1,332,216 B` (`-17.41%`)** | `5b54f896613c32bb5203d89a03037c9717d81920ebd107062d6a189e10893372` |
| `patches-0.3.0.mpp` | `6,566,018` | `5,526,000` (`5.27 MiB`) | **`-1,040,018 B` (`-15.84%`)** | `0f5e78290eb3f682123a1283290287e8036e45f66ba01384af87f89721e15e68` |

- *v0.3.0* `patches-list.json`: `3,754` bytes, `"version": "0.3.0"`

### Binary Audit (`rz-bin`)
- **v0.3.1 Result**: **PASS** on both `arm64-v8a` and `x86_64` — `rz-bin -l` (`DT_NEEDED`) lists only `libdl.so`, `libm.so`, `libc.so`; `rz-bin -E` confirms all 7 JNI exports including `Java_app_ytforge_bridge_YtForgeNative_nativeSetLanguage`.
- *Prior v0.3.0 baseline*: **PASS** on both ABIs — `DT_NEEDED` contained only `libdl.so`, `libm.so`, `libc.so`, and all 7 JNI exports were present.

---

## 3. One-Command Patcher Results (`scripts\patch-youtube.ps1`)

Input base APK: `F:\Dowload\YouTube\YouTube-21.35.448-patches-2.6.0.apk` (`216.10 MiB` / `226,592,255` bytes)

| Target | Output File | Output Size (MiB / bytes) | % Saved vs `222.75 MiB` (vs Input) | Patch Time | ZIP `lib/` ABIs Confirmed | SHA-256 |
| --- | --- | ---: | ---: | ---: | --- | --- |
| `-Target phone` (`arm64-v8a`) | `YouTube-21.35.448-ytforge-0.3.1-arm64-v8a.apk` | **`115.28 MiB`** (`120,877,878`) | **`-48.25%`** (`-46.65%` vs input) | `6.8 s` | `[arm64-v8a]` ONLY (`80.65 MiB` uncomp / `37.11 MiB` comp; `libytforge.so` `2,801,134 B` comp) | `e922a3ef6f890587097efe375009a03e826ceb9011a78604385cfa78af209e38` |
| `-Target mumu` (`x86_64`) | `YouTube-21.35.448-ytforge-0.3.1-x86_64.apk` | **`117.49 MiB`** (`123,191,998`) | **`-47.26%`** (`-45.63%` vs input) | `6.9 s` | `[x86_64]` ONLY (`93.21 MiB` uncomp / `39.32 MiB` comp; `libytforge.so` `2,975,372 B` comp) | `dc50153778e04f6b4427840ffc76c2cd4bae0b8c4714ae764cd9ab2737c55f14` |
| Clean `21.51.370` check (`arm64-v8a`) | `youtube-21.51.370-ytforge-0.3.1-check.apk` (scratch) | **`101.34 MiB`** (`106,264,127`) | — *(clean base, no morphe-patches)* | `5.6 s` | `[arm64-v8a]` ONLY (`79.17 MiB` uncomp / `36.23 MiB` comp; `libytforge.so` `2,801,134 B` comp) | `68b1289da85aa79b932f4bccc1526948ca84638a4eff5c6ffc3df5dae86b7772` |

*Prior v0.3.0 Baseline:*

| Target | Output File | Output Size (MiB / bytes) | % Saved vs `222.75 MiB` (vs Input) | Patch Time | ZIP `lib/` ABIs Confirmed | SHA-256 |
| --- | --- | ---: | ---: | ---: | --- | --- |
| `-Target phone` (`arm64-v8a`) | `YouTube-21.35.448-ytforge-0.3.0-arm64-v8a.apk` | **`115.27 MiB`** (`120,873,782`) | **`-48.25%`** (`-46.66%` vs input) | `6.7 s` | `[arm64-v8a]` ONLY (`80.65 MiB` uncomp / `37.11 MiB` comp; `libytforge.so` `2,801,046 B` comp) | `8d5ce8084b7c60be995ab359b7bdcc509bbc7cfc37dbef25056c9fdc3a937938` |
| `-Target mumu` (`x86_64`) | `YouTube-21.35.448-ytforge-0.3.0-x86_64.apk` | **`117.48 MiB`** (`123,187,902`) | **`-47.26%`** (`-45.63%` vs input) | `6.8 s` | `[x86_64]` ONLY (`93.21 MiB` uncomp / `39.32 MiB` comp; `libytforge.so` `2,975,319 B` comp) | `c41acf86c292a48b1d772afc8ab965e8a6fcc7c054d0bc387535bda73aa1385d` |

---

## 4. Live MuMu Runtime Verification (`127.0.0.1:16416`)

### `v0.3.1` Live Verification
| Metric | v0.3.1 Measured (MuMu `x86_64`) | Result |
| --- | --- | --- |
| Logcat `YTForge` banner | `libytforge.so v0.3.1 init=true abi=x86_64 host=21.35.448 lang=en` | **PASS** (`11 ms` init: `01:45:04.786` → `04.797`; Android `COLD TotalTime: 1745 ms`) |
| Crashes (`app.morphe.android.youtube`) | **`0`** (`FATAL EXCEPTION` / `UnsatisfiedLinkError` / `VerifyError` / `NoSuchMethodError` = none) | **PASS** |
| First-launch Home screen | Floating Quick Button **OFF by default**, thumbnails unobstructed (`v031_home.png`) | **PASS** |
| Warm-app `MainActivity.onNewIntent()` | `am start -a app.ytforge.ACTION_OPEN_SETTINGS -n app.morphe.android.youtube/.morphe_black_1` (NO force-stop): `Warning: Activity not started, intent has been delivered to currently running top-most instance.`, PID stayed **`31333 → 31333`**, Simple Mode dialog popped up immediately (`v031_warm_intent.png`) | **PASS** |
| Simple Mode jargon scan (13 terms) | Warm popup: `[]` • Settings tap popup: `[]` (no tab bar, clean EN copy) | **PASS** |
| `settings_fragment_cairo.xml` entry | `YTForge Settings & Plugins` visible at top of YouTube Settings (`v031_yt_settings.png`); tapping opens YTForge Simple Mode cleanly after fixing `Shell$HomeActivity` trampoline drop (`v031_yt_settings_opened.png`, PID stayed **`31333`**) | **PASS** |

*Prior v0.3.0 Baseline (Device: `ASUS_AI2205_A`, `x86_64`, `1280x720`, locale `en-US`):*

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

## 6. Compatibility, Scope Notes, `v0.3.1` Fixes & Private GitHub Repo

- `MorpheApp/morphe-patches v2.6.0` supports up to YouTube `21.35.448` (fails on `21.51.370` at `SearchResultsListBottomPaddingFingerprint`).
- `YTForge Rust Loader` patches both `21.51.370` and `app.morphe.android.youtube 21.35.448` cleanly.
- Honest Rust scope: only the YTForge companion engine is Rust; ~95% of the YouTube UI/player remains Google Java/Kotlin + Litho + `libgoogle3.so`.
- **Fixed in `v0.3.1` — Warm `onNewIntent()` & Active Launcher**: `YtForgeLoaderPatch.kt` now hooks `MainActivity.onNewIntent(Intent)` (in addition to `Application.onCreate()`) and calls `YtForgeBridge.onNewIntent(activity, intent)`, and `resolveActiveLauncher()` skips disabled icon aliases (`morphe_original_1` / `Icon1Activity`). **Live MuMu Result: PASS** — warm `am start -a app.ytforge.ACTION_OPEN_SETTINGS -n app.morphe.android.youtube/.morphe_black_1` delivered to running PID `31333` and opened YTForge Simple Mode immediately with `0` crashes and `0` jargon leaks.
- **`settings_fragment_cairo.xml` Live Test (`v0.3.1`)**: **PASS** — `YTForge Settings & Plugins` appeared right at the top of YouTube Settings above `Morphe` / `Account` (`v031_yt_settings.png`). Initial QA tap caught a real `Shell$HomeActivity` trampoline drop (trampoline finished before the 350 ms delay); after updating `YtForgeBridge.java` to hold `pendingScreen` across trampolines and target `resumedActivity`, tapping `YTForge Settings & Plugins` opened YTForge Simple Mode cleanly (`v031_yt_settings_opened.png`, PID stayed `31333`, `0` crashes).
- **Private GitHub Repository**: `https://github.com/BIOS007/YouTube-Morphe-Rust` is **Private** (only `BIOS007` can access). On Android Morphe Manager, download `patches-0.3.1.mpp` from GitHub Releases and **Local Import** it (เพื่อรับอัปเดตอัตโนมัติแบบ 1-tap URL ใน Morphe Manager ให้เปลี่ยน Repo เป็น Public ภายหลังได้). Note that `plugins/index.json` raw URLs (`raw.githubusercontent.com`) also require authentication while the repo remains Private.
- **GitHub Release (`v0.3.1`)**: Visibility **`PRIVATE`** • Release URL: `https://github.com/BIOS007/YouTube-Morphe-Rust/releases/tag/v0.3.1` • Uploaded assets: `patches-0.3.1.mpp` (`5,544,438 B`, SHA-256 `ccf6881185e6d3581eff2c422c0088c1ca1ccb3f6901195481e97f6feb01dc27`), `patches-list.json` (`3,754 B`, SHA-256 `881b84ca041c0d32e6d6c7a95eff506056a866ec92cf9cc80d477eded71fc83e`), `patches-bundle.json` (`381 B`, SHA-256 `9a8cda17f5ab1bb5e47b40bcbaa8344be4d1fa17a71f5ff1974298852b0760cf`).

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
| 14 | `C:\Users\Bi\.gemini\antigravity\brain\a12481de-86d6-490f-b584-538aa4d5f99e\v031_home.png` | `v0.3.1` clean Home screen, floating pill OFF by default |
| 15 | `C:\Users\Bi\.gemini\antigravity\brain\a12481de-86d6-490f-b584-538aa4d5f99e\v031_warm_intent.png` | `v0.3.1` warm-app `onNewIntent()` shortcut test (**PASS**, PID `31333`, `0` jargon) |
| 16 | `C:\Users\Bi\.gemini\antigravity\brain\a12481de-86d6-490f-b584-538aa4d5f99e\v031_yt_settings.png` | `v0.3.1` `YTForge Settings & Plugins` visible at top of YouTube Settings |
| 17 | `C:\Users\Bi\.gemini\antigravity\brain\a12481de-86d6-490f-b584-538aa4d5f99e\v031_yt_settings_opened.png` | `v0.3.1` tapping `YTForge Settings & Plugins` opened YTForge Simple Mode (**PASS**, PID `31333`) |
