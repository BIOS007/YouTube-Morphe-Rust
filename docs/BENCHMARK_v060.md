# YTForge v0.6.0 — Benchmark & Live QA Report (MuMu Android 12 `x86_64`)

Measured apples-to-apples on **MuMu Player (`127.0.0.1:16416`, `ASUS_AI2205_A`, Android 12, `x86_64,arm64-v8a,x86,armeabi-v7a,armeabi`)** before and after installing `YTForge v0.6.0` (Phase 4 — Deep Rust Optimization).

---

## 1. Live Device Performance Comparison

| Metric | Stock YouTube (`21.51.370`) | YTForge v0.5.3 (`21.35.448`) | YTForge v0.6.0 (`21.35.448`) | v0.6.0 vs v0.5.3 |
| --- | ---: | ---: | ---: | ---: |
| Primary ABI | `x86_64` | `x86_64` | `x86_64` | — |
| APK Size (`base.apk`) | `213,759,873 B` (`203.86 MiB`) | `124,028,005 B` (`118.28 MiB`) | `124,068,965 B` (`118.32 MiB`) | `+40,960 B` (`+0.03%`; `-41.96%` vs stock) |
| Cold `TotalTime` (3 runs, ms) | `1493, 1531, 1462` | `1875, 1283, 1779` | `1683, 1468, 1470` | — |
| Cold `TotalTime` Median / Avg | **1,493 ms** / 1,495.3 ms | **1,779 ms** / 1,645.7 ms | **1,470 ms** / **1,540.3 ms** | **-309 ms med (-17.37%)**, `-23 ms` vs stock |
| Cold `WaitTime` (3 runs, ms) | `1496, 1534, 1468` | `1878, 1285, 1782` | *(only med/avg logged)* | — |
| Cold `WaitTime` Median / Avg | 1,496 ms / 1,499.3 ms | 1,782 ms / 1,648.3 ms | **1,473 ms** / **1,543.0 ms** | `-309 ms` med |
| `libytforge.so` init (3 runs, ms) | N/A | `10, 9, 11` (med `10`, avg `10.0`) | `11, 10, 10` (med **`10`**, avg `10.3`) | `~0 ms` |
| `Views=` at +6s | `321` (`Shell$HomeActivity`)* | **`506`** (Home feed) | **`506`** (Home feed) | exact match |
| `TOTAL PSS` (+6s, KB) | `250,810 KB` (`244.93 MiB`) | `388,204 KB` (`379.11 MiB`) | `411,258 KB` (`401.62 MiB`) | `+23,054 KB` (`+5.94%`, mostly clean `Code` mmap) |
| `TOTAL RSS` (+6s, KB) | `442,688 KB` | `622,036 KB` | `625,212 KB` | **`+3,176 KB` (`+0.51%`)** |
| `Private Dirty` (+6s, KB) | `137,780 KB` | `187,860 KB` | `190,640 KB` | **`+2,780 KB` (`+1.48%`)** |
| `Native Heap` Summary / Alloc | `60,408` / `38,835 KB` | `101,512` / `83,390 KB` | `103,344` / **`83,580 KB`** | `+1,832 KB` / **`+190 KB` alloc** |
| `Dalvik Heap` Pss / Java Sum | `49,007` / `51,344 KB` | `52,736` / `55,300 KB` | `53,737` / `56,296 KB` | `+1,001 KB` |
| `Code` (App Summary, KB) | `95,228 KB` | `142,796 KB` | `162,648 KB` | `+19,852 KB` (clean `.apk/.so/.jar` mmap) |
| `Private Other` (KB) | `18,828 KB` | `22,204 KB` | `23,152 KB` | `+948 KB` |
| Idle CPU (`top -b -n 1`, +6s) | `0.0%` (`TIME+ 0:05.89`) | `0.0%` (`TIME+ 0:09.00`) | `0.0%` (`TIME+ 0:08.95`) | `0.0%` |
| Android SQLite (`meminfo`) | `846 KB` mem / `540 KB` dbsz | `1,328 KB` mem / `532 KB` dbsz | `1,409 KB` mem / `532 KB` dbsz | Rust DB in WAL (`233.2 KiB`) |

> **Measurement Caveat:** On the Stock YouTube `21.51.370` snapshot at +6s, `topResumedActivity` still reported `.Shell$HomeActivity` with **`Views=321`**, whereas both Morphe `v0.5.3` and `v0.6.0` were fully settled on the Home feed with **`Views=506`**. The `v0.6.0` vs `v0.5.3` comparison is apples-to-apples (`Views=506` on both). `run-as` is blocked on non-debuggable release APKs; Android SQLite numbers above come from `dumpsys meminfo` and exclude the Rust `rusqlite` DB (which is reported directly by YTForge's `CachePerfStats` telemetry).

---

## 2. Binary Footprint & Build Metrics (`v0.6.0` vs `v0.5.3`)

| Artifact | Size (`v0.6.0`) | Delta vs `v0.5.3` | SHA-256 |
| --- | ---: | ---: | --- |
| `arm64-v8a/libytforge.so` | `5,734,336 B` (`5.47 MiB`) | `+64,896 B` (`+1.14%`) | `5DB01E8796525B183DE0E3F1EC873276E9A1580462FF00B61994C870A275FABF` |
| `x86_64/libytforge.so` | `6,631,816 B` (`6.32 MiB`) | `+82,432 B` (`+1.26%`) | `83B9AA0C73F3F0EE49FAF5D05B7EBE1607DBF9691607B24B202FCB94A150D08D` |
| `patches-0.6.0.mpp` (standalone) | `5,808,448 B` (`5.54 MiB`) | `+67,300 B` (`+1.17%`) | `35415939DF3FD1399F55C83E69C499E4BEC324511A670572C2DB38105025792D` |
| `patches-0.6.0-combined.mpp` (released as `patches-0.6.0.mpp`) | `30,469,431 B` (`29.06 MiB`) | `+67,301 B` (`+0.22%`) | `D78B5020C083C10D38068F84A402D5AAFCFF47B2388212D9133CFE5B215A16A7` |
| MuMu APK (`x86_64`, `144/144`, `failed=0`) | `124,068,965 B` (`118.32 MiB`) | `+40,960 B` (`+0.03%`) | `905272DF98DB1C7E5A0C7587ECC1F7DCA8A65A6CD4A9674C9EC1854E225B6DBB` |
| Phone APK (`arm64-v8a`, `144/144`, `failed=0`, local `dist/`) | `121,742,557 B` (`116.10 MiB`) | — | `97D157DB323A227C5102DE9D8C6428A350C4C309F6FE37EEEF60EB10DC9ECE77` |

- **JNI Exports**: `16/16` verified via `llvm-nm -D --defined-only` on both `arm64-v8a` and `x86_64`.
- **Rust Tests**: `cargo test --workspace` — **`35 passed; 0 failed`** (`ytforge-core`: `32`, `ytforge-runtime`: `3`, `ytforge-loader`: `0`).
- **Combined Bundle**: `Merged DEX count: 1` (`MorpheApp/morphe-patches v2.7.0` + `YTForge v0.6.0`).
- **Patch Time (`morphe-desktop 2.8.0`)**: `x86_64` `36.4s` (`39.05s` wall), `arm64-v8a` `35.8s` (`38.91s` wall).

---

## 3. Live E2E Telemetry & Loopback Proxy Verification (`v0.6.0`)

- **Warm Settings (`ACTION_OPEN_SETTINGS`)**: **PASS** — `Companion Morphe Loader • v0.6.0` (0 crashes).
- **SQLite Engine Live Readout (`CachePerfStats`)**: **PASS** —
  `WAL • 4096B page • 233.2 KiB • 3 kv / 1 idx`
- **Fetcher Pool Live Readout (`FetcherMetrics`)**: **PASS** —
  Initial: `0 req • 0 coalesced • 0 cache_hits • 0 net • 0 avg ms`
  After Share Inspect: **`1 req • 0 coalesced • 1 cache_hits • 2 net • 302 avg ms`** (`3 fresh / 3 total entries`)
- **Optimize SQLite (`PRAGMA optimize`)**: **PASS** — `Runtime Status` updated to `Optimized SQLite (PRAGMA optimize)`, 0 crashes.
- **Loopback Filter Proxy (`127.0.0.1:41721` via `adb forward`)**: **PASS** —
  - `GET /health` → `200 OK`, header `X-YTForge-Proxy: loopback-v0.6.0`:
    ```json
    {"blocked":1,"filtered":0,"ok":true,"port":41721,"requests":5,"running":true}
    ```
  - `POST /filter/json` (valid `SponsorSegment` schema incl. `uuid`/`locked`/`votes`, ANSI `\u001b[31m`, 0ms `skip`, valid `skip`, `poi`) → `200 OK`, header `X-YTForge-Proxy: loopback-v0.6.0`:
    ```json
    {"filter_tags":["sanitize-metadata"],"segments":[{"action_type":"skip","category":"sponsor","end_ms":20000,"locked":true,"start_ms":10000,"uuid":"valid-skip","votes":7},{"action_type":"poi","category":"poi_highlight","end_ms":30000,"locked":false,"start_ms":30000,"uuid":"good-poi","votes":3}],"title":"HelloWorld"}
    ```
    *(Compact payload omitting required `uuid`/`locked`/`votes` cleanly returned `400 {"error":"invalid JSON payload: expected EnrichedVideo or {title, segments}"}`.)*
  - `GET /proxy?url=http://127.0.0.1:22/` → **`403 Forbidden`** (SSRF guard blocked loopback target).
  - `GET /stats` → `200 OK`:
    ```json
    {"running":true,"listen_addr":"127.0.0.1:41721","port":41721,"total_requests":8,"filtered_responses":1,"blocked_requests":2,"last_error":"blocked: loopback IPv4 blocked"}
    ```
  - Toggled cleanly back **OFF** (`OFF • req 8 / filtered 1 / blocked 2 (localhost-only, no TLS MITM)`).
- **Share → YTForge Inspect (`YtForgeShareActivity`, `https://youtu.be/aqz-KE-bpKQ`)**: **PASS** — opened `Video Signal Inspector` with `aqz-KE-bpKQ` prefilled.
- **Crash Check (`logcat -d -s AndroidRuntime:E`)**: **`NONE` (0 crashes)**.

---

## 4. Context vs Standalone `RustForgeYT v1.2.0`

**YouTube Morphe + YTForge** keeps ~95% of Google's official YouTube client (Java/Kotlin + Litho + `libgoogle3.so`) so you get the exact original YouTube UI + Morphe patches + YTForge's native Rust companion engine (`~10 ms` init, `+190 KB` Native Heap alloc delta in `v0.6.0`).

If you want minimum APK size and RAM footprint instead of the full official YouTube UI, use standalone **`RustForgeYT v1.2.0`** (`F:\Dowload\Project\YouTube-Rust-Client`):
- APK: **`7.94 MiB`** (`arm64-v8a` Compose + Rust)
- RAM: **`112.3 MB PSS`** (**71.7% less** than official YouTube `21.51.370` measured previously at `397.5 MB PSS`)
