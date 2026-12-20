# คู่มือแพตช์และใช้งาน YTForge v0.3.1 (ฉบับเข้าใจง่าย)

คู่มือนี้อธิบายวิธีแพตช์และใช้งาน **YouTube Morphe + YTForge v0.3.1** ทั้งบนคอม (Windows) และบนมือถือ Android แบบไม่ต้องงงศัพท์เทคนิค พร้อมบอกความจริงเรื่องขนาดไฟล์, RAM, และความเร็วแบบตรงไปตรงมา

> **Public Repository:** ซอร์สโค้ดและไฟล์ Release อยู่ที่ `https://github.com/BIOS007/YouTube-Morphe-Rust` (เปิดเป็น **Public** แล้ว!)  
> - **ใส่ URL ใน Morphe Manager บนมือถือเพื่ออัปเดตอัตโนมัติได้เลย:** `https://github.com/BIOS007/YouTube-Morphe-Rust`  
> - **Release ล่าสุด `v0.4.0`**: `https://github.com/BIOS007/YouTube-Morphe-Rust/releases/tag/v0.4.0` *(เพิ่ม Share Sheet `YTForge Inspect`, เมนูตั้งค่าไทย/อังกฤษไร้ศัพท์เทคนิค, และเปิด Repo Public)*
> - **Windows Task Scheduler:** ตั้งงาน **`YTForge Auto-Patch`** รัน `watch-and-patch.ps1 -Target phone -Once` ทุกวันเวลา `09:00` ไว้แล้ว!

---

## 1. เลือกแบบไหนดี? (เปรียบเทียบขนาด / RAM / ความเร็ว)

| ตัวเลือก | ขนาด APK | RAM (`TOTAL PSS`) | พื้นที่บน MuMu (App / Data / Total) | เหมาะกับใคร |
| --- | ---: | ---: | --- | --- |
| **YouTube Morphe + YTForge v0.2.0** (Universal 4 ABIs) | `222.75 MiB` | — | `404 MB` / `199 MB` / `606 MB` | รุ่นเก่า (เก็บทุก ABI ไว้ในไฟล์เดียว) |
| **YouTube Morphe + YTForge v0.3.0** (`-Target phone`, `arm64-v8a`, *ฐานอ้างอิง*) | **`115.27 MiB`** *(ลดลง **48.25%**)* | *(ดูผลวัดบนเครื่องจริง)* | *(เฉพาะมือถือ `arm64-v8a`)* | มือถือ Android ทั่วไปที่อยากได้หน้าตา YouTube ต้นฉบับ + Morphe + YTForge |
| **YouTube Morphe + YTForge v0.3.0** (`-Target mumu`, `x86_64`, *ฐานอ้างอิง*) | **`117.48 MiB`** *(ลดลง **47.26%**)* | **`436.7 MiB`** *(Home feed, `447,176 KB`)* / `405.1 MiB` *(หน้า dialog MicroG)* | **`296 MB`** / `4.29 MB` *(Cache `3.58 MB`)* / **`304 MB`** | MuMu Player / Emulator บน Windows |
| **RustForgeYT v1.2.0** *(แอปแยก Pure Rust)* | **`7.94 MiB`** | **`112.3 MB`** *(ประหยัดกว่า 71.7%)* | เล็กมาก | คนที่เน้นเบา ประหยัดพื้นที่และ RAM สูงสุด |

> **ผลบิลด์จริง `v0.3.1` (ตรวจยืนยันแล้ว):**  
> - `patches-0.3.1.mpp`: **`5,544,438 B` (`5.29 MiB`, `-15.56%` จาก v0.2.0)** | SHA-256 `ccf6881185e6d3581eff2c422c0088c1ca1ccb3f6901195481e97f6feb01dc27`  
> - `libytforge.so` (`arm64-v8a`): **`5,479,488 B` (`5.23 MiB`, `-22.75%`)** | SHA-256 `cc7eb36de6ba07b6fff4b9393e0a72c3a55f103e3bd76fdc0236f3246493e9e6`  
> - `libytforge.so` (`x86_64`): **`6,321,032 B` (`6.03 MiB`, `-17.41%`)** | SHA-256 `e943d025696e1181217dbf9e6ed7733f775b91042b2bbc98cec054c9e44626b8`  
> - APK `-Target phone` (`arm64-v8a`): **`115.28 MiB` (`120,877,878 B`, `-48.25%` จาก v0.2.0)** | SHA-256 `e922a3ef6f890587097efe375009a03e826ceb9011a78604385cfa78af209e38`  
> - APK `-Target mumu` (`x86_64`): **`117.49 MiB` (`123,191,998 B`, `-47.26%` จาก v0.2.0)** | SHA-256 `dc50153778e04f6b4427840ffc76c2cd4bae0b8c4714ae764cd9ab2737c55f14`

> **หมายเหตุอ้างอิง RAM**: YouTube ทางการ `21.51.370` ใช้ RAM `397.5 MB PSS` (เทียบแล้ว `RustForgeYT v1.2.0` ประหยัด RAM ลง **71.7%** จาก `397.5` เหลือ `112.3 MB PSS`) ส่วนบน MuMu `x86_64` ตัว `YouTube Morphe + YTForge v0.3.0` วัดได้ `405.1 MiB` (`414,776 KB`) ตอนหน้า dialog MicroG และ `436.7 MiB` (`447,176 KB`) ตอนหน้า Home feed (เพราะตัวแอปหลักยังเป็น YouTube ของ Google)

### ความจริงเรื่อง Rust และความเร็ว (ไม่ขายฝัน!)
- ใน **YouTube Morphe + YTForge** ส่วนที่เขียนด้วย Rust คือ **เฉพาะเครื่องยนต์เสริม YTForge เท่านั้น** (DeArrow, Return YouTube Dislike, SponsorBlock, แคช SQLite, ตัวรันปลั๊กอิน QuickJS `.js` / `wasmi` `.wasm`, และโครงสร้าง UI-wire) ซึ่งเริ่มต้นรอบ warm-DB แค่ **`10–19 ms`** *(วัดจริงบน MuMu: `10 ms`, `19 ms`, `10 ms`; สร้างฐานข้อมูลครั้งแรก `183 ms`)* และอ่านข้อมูลซ้ำจากแคช SQLite ได้ทันที
- หน้าจอ YouTube, ฟีด, คอมเมนต์ และตัวเล่นวิดีโอราว **95%** ยังเป็นโค้ด **Java/Kotlin + Litho + `libgoogle3.so`** ของ Google ตามเดิม
- ดังนั้น **YouTube Morphe + YTForge** จะไม่ได้ทำให้ตัวแอป YouTube เบาเท่า `RustForgeYT` — แต่จะให้ **ประสบการณ์ YouTube ต้นฉบับเต็มรูปแบบ + ม็อดจาก Morphe + ส่วนเสริม YTForge** และเมื่อแพตช์แบบ Single-ABI (`phone` / `mumu`) ขนาดไฟล์ APK ลดจาก **`222.75 MiB`** เหลือ **`115.27 MiB`** (`-48.25%`) / **`117.48 MiB`** (`-47.26%`) เลย!

---

## 2. เวอร์ชัน YouTube และนามสกุลไฟล์ที่รองรับ

- ชุดแพตช์ทางการ **`MorpheApp/morphe-patches` รุ่น stable (`v2.6.0`)** รองรับสูงสุดที่ **`21.35.448`**
- ชุดแพตช์ **`MorpheApp/morphe-patches` รุ่น pre-release (`v2.7.0-dev.10`, `--prerelease`)** แพตช์ **`21.51.370`** คู่กับ `YTForge v0.3.1` ผ่านสะอาด (`145` patches, `0` failed, ทดสอบสดบน MuMu `init=17 ms` และ `libytforge.so v0.3.1` โหลดได้ `11 ms` บน `iQOO Z9 Turbo` Android `16`)
- **นามสกุลไฟล์ต้นทางที่รองรับ:** **`.apk`**, **`.apkm`**, **`.apks`**, และ **`.xapk`** *(ตัว `morphe-desktop-2.8.0-all.jar` มี `SplitArchive` รวม split bundle เป็น APK อัตโนมัติ)*
- **คำเตือนสำคัญ (เจอจริงบน `iQOO Z9 Turbo`):** **ห้ามแพตช์ `YTForge` เดี่ยวๆ บน `com.google.android.youtube` โดยไม่รวม `MorpheApp/morphe-patches` / `GmsCore support`** เพราะ Google Play Services จะบล็อกลายเซ็นที่เซ็นใหม่และปิดแอปทันทีด้วย `FATAL EXCEPTION: DG` (`PackageVerificationRslt: not allowed`) — สคริปต์ `patch-youtube.ps1` รุ่นใหม่มีตัวล็อกความปลอดภัยตรวจ `GmsCore support` และจับคู่ `Morphe` ให้อัตโนมัติแล้ว!

---

## 3. วิธีแพตช์บนคอม (Windows) — คำสั่งเดียวจบ!

### สิ่งที่ต้องมี
1. **Java 21** (สคริปต์รองรับ `java` ใน `PATH` หรือ `C:\Program Files\Eclipse Adoptium\jdk-21.0.13.10002-hotspot\bin\java.exe`)
2. **`morphe-desktop-2.8.0-all.jar`** อยู่ที่ `F:\Dowload\Project\Tools\Morphe\morphe-desktop-2.8.0-all.jar`
3. ไฟล์ **`patches-0.3.1.mpp`** ใน `patches\build\libs\` *(หากยังไม่มี ให้รัน `.\scripts\build-all.ps1 -GenerateList` ก่อน)*
4. ไฟล์ฐาน **`YouTube-21.35.448-patches-2.6.0.apk`** (ค่าเริ่มต้นอยู่ที่ `F:\Dowload\YouTube\`)

### รันคำสั่งใน PowerShell (ภายในโฟลเดอร์ `F:\Dowload\Project\YouTube Morphe Rust`)

- **สำหรับมือถือ Android (`arm64-v8a` — แนะนำ!)**:
  ```powershell
  .\scripts\patch-youtube.ps1 -Target phone
  ```
- **สำหรับ MuMu Player (`x86_64`)**:
  ```powershell
  .\scripts\patch-youtube.ps1 -Target mumu
  ```
- **แพตช์แล้วสั่งติดตั้งเข้า MuMu อัตโนมัติ**:
  ```powershell
  .\scripts\patch-youtube.ps1 -Target mumu -Install
  ```
- **รองรับไฟล์ `.apkm` / `.apks` / `.xapk` + ส่งเข้ามือถือ OriginOS อัตโนมัติ**:
  ```powershell
  .\scripts\patch-youtube.ps1 -ApkPath "F:\Dowload\YouTube\youtube-21.51.370.apkm" -Target phone -PushOnly
  ```
- **ดึง YouTube ที่ติดตั้งในมือถือผ่าน ADB มาแพตช์แล้วส่งกลับ**:
  ```powershell
  .\scripts\patch-youtube.ps1 -PullFromDevice -Target phone -PushOnly
  ```
- **เฝ้าโฟลเดอร์และแพตช์อัตโนมัติเมื่อวางไฟล์ใหม่ (`watch-and-patch.ps1`)**:
  ```powershell
  # ตรวจ 1 รอบแล้วจบ (เหมาะกับคลิกเดียวหรือ Task Scheduler)
  .\scripts\watch-and-patch.ps1 -Target phone -Once

  # เฝ้าต่อเนื่องทุก 15 วิ + ส่งเข้ามือถือผ่าน /sdcard/Download/
  .\scripts\watch-and-patch.ps1 -Target phone -PushToPhone
  ```
- **ตั้งเวลาอัตโนมัติบน Windows Task Scheduler (รันทุกวันตอนเปิดคอม / วันละครั้ง)**:
  ```powershell
  schtasks /Create /TN "YTForge Auto-Patch" /SC DAILY /ST 09:00 /TR "powershell.exe -NoProfile -ExecutionPolicy Bypass -File \"F:\Dowload\Project\YouTube Morphe Rust\scripts\watch-and-patch.ps1\" -Target phone -Once"
  ```
- **ระบุไฟล์ APK หรือ Serial เอง**:
  ```powershell
  .\scripts\patch-youtube.ps1 -ApkPath "F:\path\to\YouTube-21.35.448-patches-2.6.0.apk" -Target phone -OutDir ".\dist" -DeviceSerial "10CEAU1XEX001B2"
  ```
- **แบบ Universal (เก็บทุก ABI — ไฟล์จะใหญ่กว่ามาก)**:
  ```powershell
  .\scripts\patch-youtube.ps1 -Target universal
  ```

สคริปต์จะแสดงผลเปรียบเทียบขนาด **ก่อนแพตช์ vs หลังแพตช์ (MiB และ % ที่ประหยัดได้)** พร้อมตรวจยืนยันให้ว่าใน `lib/` ของ APK มีเฉพาะ ABI ที่เลือกเท่านั้น

### ทิปติดตั้งลงมือถือ OriginOS (vivo V2352A)
บนมือถือ **vivo OriginOS (V2352A)** การสั่ง `adb install` ตรงๆ อาจติดหน้าต่างเตือนหรือถูกบล็อกได้ แนะนำให้คัดลอกไฟล์ลงโฟลเดอร์ดาวน์โหลดแล้วแตะติดตั้งเอง:
```powershell
adb push ".\dist\<ชื่อไฟล์ที่สคริปต์สร้าง>.apk" /sdcard/Download/
```
จากนั้นเปิดแอปจัดการไฟล์บนมือถือ → `Download` → แตะไฟล์ `.apk` เพื่อติดตั้งได้เลย

---

## 4. วิธีแพตช์บนมือถือ Android (Morphe Manager)

> **สำคัญ — Private Repo (`https://github.com/BIOS007/YouTube-Morphe-Rust`):**  
> Repository นี้ถูกตั้งค่าเป็น **Private (ส่วนตัว)** มีเพียงบัญชี **`BIOS007`** ที่เข้าถึงได้ ดังนั้นแอป Morphe Manager บนมือถือ Android **ยังไม่สามารถดึงอัปเดตผ่าน URL อัตโนมัติแบบไม่ต้องล็อกอินได้**  
> - **วิธีใช้งานตอนนี้**: ล็อกอิน GitHub ด้วยบัญชี `BIOS007` → ดาวน์โหลด **`patches-0.3.1.mpp`** จากหน้า **GitHub Releases** → นำเข้าแบบ **Local Import (ไฟล์ในเครื่อง)** ใน Morphe Manager  
> - **หากต้องการ 1-Tap URL Auto-Update ในอนาคต**: สามารถเข้าไปเปลี่ยนการมองเห็นของ Repo จาก **Private → Public** ในหน้า GitHub Settings ภายหลังได้ *(รวมถึงลิงก์ `raw.githubusercontent.com` ของ `plugins/index.json` ก็จะเปิดให้โหลดตรงๆ โดยไม่ต้องใช้ Token เมื่อเปลี่ยนเป็น Public)*  
> - **URL Release `v0.3.1`**: `https://github.com/BIOS007/YouTube-Morphe-Rust/releases/tag/v0.3.1`  
> - **SHA-256 `patches-0.3.1.mpp`**: `ccf6881185e6d3581eff2c422c0088c1ca1ccb3f6901195481e97f6feb01dc27`

### ขั้นตอน
1. คัดลอกไฟล์ **`patches-0.3.1.mpp`** ที่ดาวน์โหลดจาก GitHub Releases (หรือที่บิลด์เองจากคอม) ไปไว้ในมือถือ (เช่น `/sdcard/Download/`)
   - **ระวังอย่าเลือกผิดไฟล์**: ห้ามใช้ `patches-0.3.1-javadoc.mpp` หรือ `patches-0.3.1-sources.mpp` ให้ใช้ไฟล์ **`patches-0.3.1.mpp`** เท่านั้น
2. เปิดแอป **Morphe Manager** → ไปที่เมนู **Patches / แหล่งแพตช์ (Patch Sources)** → เลือกเพิ่มแบบ **ไฟล์ในเครื่อง (Local)** → เลือก `patches-0.3.1.mpp`
3. เลือกแอปฐาน **YouTube `21.35.448`** (รุ่นนิ่งสุด) หรือ **`21.51.370`** (ต้องเปิด **pre-release** ของ `MorpheApp/morphe-patches`!) — หรือใช้ไฟล์ `.apkm`/`.apks`/`.xapk`
   - **คำเตือนสำคัญ:** ต้องเลือก **2 แหล่งแพตช์พร้อมกัน** คือ **`MorpheApp/morphe-patches` (มี `GmsCore support`)** + **`YTForge Rust Loader Patches 0.3.1`** **ห้ามติ๊ก `YTForge` เดี่ยวๆ แหล่งเดียว** บน `com.google.android.youtube` มิฉะนั้นแอปจะเด้งปิดด้วย `FATAL EXCEPTION: DG / PackageVerificationRslt: not allowed`!
   - หากในเครื่องมี `app.morphe.android.youtube` ที่เซ็นด้วยคีย์อื่น (เช่นจาก `com.revanced.net.revancedmanager`) ให้ถอนตัวเก่าออก 1 ครั้งก่อนติดตั้งตัวใหม่
4. ตรวจสอบรายการแพตช์ของ YTForge:
   - **`YTForge Rust Loader`**: เปิดไว้เป็นค่าเริ่มต้น (`default = true`)
   - **`YTForge Safe Clone`**: ปิดไว้เป็นค่าเริ่มต้น (`default = false`) — เปิดเฉพาะกรณีอยากโคลนติดตั้งคู่กับ YouTube ทางการ
5. กด **Patch** แล้วติดตั้ง *(หากต้องการไฟล์ขนาดเล็กสุดบนมือถือ แนะนำแพตช์บนคอมด้วย `.\scripts\patch-youtube.ps1 -Target phone` เพราะจะตัด ABI อื่นด้วย `--striplibs arm64-v8a` ให้อัตโนมัติ)*

### หมายเหตุเรื่อง MicroG RE 7.6.2 vs GmsCore
- หากติดตั้งแพ็กเกจ **`app.morphe.android.youtube`** จำเป็นต้องมีตัวช่วยล็อกอินบัญชี Google เช่น **GmsCore (`app.revanced.android.gms`)** หรือ **MicroG RE `7.6.2`**
- ควรเลือกใช้ตัวที่ตรงกับแพตช์ GmsCore จากชุด `morphe-patches` และหลีกเลี่ยงการลง MicroG/GmsCore คนละสายหรือคนละลายเซ็นทับกัน หากพบปัญหาล็อกอิน ให้ตรวจชื่อแพ็กเกจที่ติดตั้งไว้ในมือถือให้ชัดเจนก่อนลงใหม่

---

## 5. วิธีใช้งาน YTForge แบบง่าย

### เปิดหน้า YTForge ได้ 2 ทาง
1. **ทางลัดแอป (App Shortcut — แนะนำ ใช้ได้แม้ Google เปลี่ยนหน้าตั้งค่า)**: กดค้างที่ไอคอนแอป YouTube บนหน้าจอโฮม → แตะ **YTForge** (`ตั้งค่า YTForge` / `YTForge Settings`)
2. **เมนูตั้งค่าใน YouTube**: เปิด YouTube → **ตั้งค่า (Settings)** → **`YTForge Settings & Plugins`**  
   - **ผลทดสอบสดบน MuMu `v0.3.1`: ผ่าน (PASS)** — เมนู `YTForge Settings & Plugins` แสดงอยู่ด้านบนสุดของหน้าตั้งค่า YouTube และแตะเปิดหน้า YTForge Simple Mode ได้จริงโดยไม่เด้งหรือแครช *(แก้ปัญหา trampoline `Shell$HomeActivity` ปิดตัวเองก่อนครบดีเลย์แล้ว)*

> **แก้ไขแล้วใน v0.3.1 — ทางลัดแอปตอนเปิด YouTube ค้างอยู่ (`MainActivity.onNewIntent()`)**:  
> ตัวแพตช์เพิ่ม hook `YtForgeBridge.onNewIntent(activity, intent)` ใน `MainActivity.onNewIntent()` แล้ว ทำให้สามารถกดทางลัด **YTForge** (`app.ytforge.ACTION_OPEN_SETTINGS`) เปิดหน้าตั้งค่าได้แม้ YouTube กำลังเปิดทำงานอยู่เบื้องหลังโดยไม่ต้องปัดปิดแอปก่อน  
> - **ผลทดสอบสดบน MuMu `v0.3.1`: ผ่าน (PASS)** — ส่ง `ACTION_OPEN_SETTINGS` ขณะ YouTube เปิดค้างอยู่ (`PID 31333`, ไม่ force-stop) หน้า YTForge Simple Mode เด้งขึ้นมาทันที แครช `0` และไม่มีศัพท์เทคนิคหลุด

### โหมดใช้งานทั่วไป (Simple Mode — ค่าเริ่มต้นตั้งแต่ v0.3.0 / ใช้ต่อใน v0.3.1)
หน้าแรกออกแบบมาให้สะอาดตา **ไม่มีแถบแท็บรก และไม่มีศัพท์เทคนิค**:
- **ปรับชื่อและปกคลิปให้น่าเชื่อถือ** *(DeArrow)*
- **แสดงจำนวน Dislike** *(Return YouTube Dislike)*
- **ตรวจจับช่วงสปอนเซอร์** *(SponsorBlock)*
- **ปุ่มลัดลอยบนหน้าจอ (Floating Quick Button)**: **ปิดไว้เป็นค่าเริ่มต้น** เพื่อไม่บังหน้าปกคลิปบนหน้า Home (เปิดใหม่เมื่อไรก็ได้; กดค้างที่ปุ่มลอยเพื่อซ่อนได้)
- **ล้างแคชข้อมูล**: ล้างข้อมูลเสริมที่ YTForge เก็บไว้ พร้อมแสดงจำนวนรายการแบบเข้าใจง่าย
- **ภาษา**: เลือกได้ระหว่าง **Auto** (ตรวจจับภาษาเครื่องอัตโนมัติ) / **ไทย** / **English**
- **โหมดนักพัฒนา (Developer Mode)**: ปิดไว้เป็นค่าเริ่มต้น

### โหมดนักพัฒนา (Developer Mode)
เมื่อเปิดสวิตช์ **โหมดนักพัฒนา (ปลั๊กอิน & ตรวจสอบ)** หน้า YTForge จะแสดงครบ **3 แท็บปักหมุด (`Settings | Plugins | Inspector`)**:
- ดูข้อมูลระบบ (ABI, เวอร์ชันแอปโฮสต์, สถานะ SQLite Cache)
- ติดตั้งปลั๊กอินตัวอย่างได้ทั้ง **`[JS]` (QuickJS)** และ **`[WASM]` (`wasmi`)**
- ตั้งค่าลิงก์คลังปลั๊กอิน HTTPS Registry (`index.json`)
- ใช้แท็บ **Inspector** ตรวจสอบข้อมูลคลิป (เช่น `aqz-KE-bpKQ`) เพื่อดูผล `[LIVE OK]` และ `[CACHE HIT]`

---

## 6. ทำไมพื้นที่จัดเก็บเดิมถึงขึ้น 404 MB / 606 MB และวิธีลดพื้นที่

### สาเหตุที่ v0.2.0 กินพื้นที่เยอะบน MuMu
- ไฟล์ APK `v0.2.0` (`222.75 MiB`) เก็บไลบรารีไว้ครบทั้ง **4 ABIs** รวม **`144.57 MiB`**:
  - `x86_64`: `39.91 MiB`
  - `x86`: `37.95 MiB`
  - `arm64-v8a`: `37.64 MiB`
  - `armeabi-v7a`: `29.07 MiB`
- ตัวแพตช์เปิด `extractNativeLibs="true"` ทำให้ Android แตกไฟล์ไลบรารีออกมาในระบบอีก **`94.48 MiB`** (บน `x86_64`)
- เมื่อรวมกับไฟล์ DEX/ทรัพยากรของ YouTube และข้อมูลผู้ใช้/แคช (`199 MB`) หน้า Settings Storage บน MuMu จึงขึ้นเป็น **`404 MB` App size / `199 MB` User data / `606 MB` Total**

### วิธีลดพื้นที่ทันที
1. **แพตช์ใหม่แบบ Single-ABI** ด้วย `.\scripts\patch-youtube.ps1 -Target phone` (มือถือ) หรือ `-Target mumu` (MuMu) เพื่อตัดอีก 3 ABI ที่เครื่องไม่ได้ใช้ทิ้งไป — ผลวัดจริงบน MuMu ลดจาก **`404 MB` App / `606 MB` Total** เหลือ **`296 MB` App / `304 MB` Total** *(ประหยัด App size **-108 MB / -26.7%**, Total **-302 MB / -49.8%**, User data `4.29 MB`, Cache `3.58 MB`)*
2. **ล้างแคช YTForge**: เปิด YTForge → กด **ล้างแคชข้อมูล** (ลบเฉพาะแคชชั่วคราวของ DeArrow/RYD/SponsorBlock)
3. **ล้างแคช YouTube ใน Android**: เข้า **ตั้งค่าเครื่อง → แอป → YouTube Morphe → ที่เก็บข้อมูล → ล้างแคช (Clear cache)** *(ระวังอย่ากด "ล้างข้อมูล / Clear data" ถ้าไม่อยากตั้งค่าใหม่)*
4. **ถ้าต้องการพื้นที่และ RAM เล็กสุดๆ**: เลือกใช้ **`RustForgeYT v1.2.0`** แทน (`7.94 MiB` APK, `112.3 MB PSS` RAM)

---

## 7. แก้ปัญหาเบื้องต้น (FAQ)

- **ไม่เห็นเมนู `YTForge Settings & Plugins` ในตั้งค่า YouTube?**  
  ใช้วิธีกดค้างไอคอนแอป YouTube → ทางลัด **YTForge** ได้เลย *(ใน `v0.3.1` แก้ hook `MainActivity.onNewIntent()` แล้ว เปิดได้ทันทีแม้ YouTube ยังเปิดอยู่เบื้องหลัง)*
- **แตะทางลัด YTForge แล้วหน้าจะเปิดเลยไหมถ้า YouTube เปิดค้างอยู่?**  
  ใน **`v0.3.1`** แก้ไขแล้วด้วย `MainActivity.onNewIntent()` hook — ไม่จำเป็นต้องปัดปิดแอปก่อนเหมือนใน `v0.3.0` *(ทดสอบสดบน MuMu ผ่าน 100% — ดูรายละเอียดใน [`docs/USER_QA_REPORT.md`](USER_QA_REPORT.md))*
- **บนหน้า Home มีปุ่มลอยบังปกคลิป?**  
  ตั้งแต่ `v0.3.0` (รวม `v0.3.1`) ปุ่มลอยถูก **ปิดไว้เป็นค่าเริ่มต้น** แล้ว หากเผลอเปิด สามารถกดค้างที่ปุ่มลอยเพื่อซ่อน หรือเข้าไปปิดในหน้า YTForge ได้ทันที
- **สั่ง `adb install` ลง vivo / OriginOS ไม่ผ่าน?**  
  ให้ใช้ `adb push <ไฟล์.apk> /sdcard/Download/` แล้วเปิดติดตั้งจากแอปจัดการไฟล์บนมือถือแทน
- **ลืมวิธีเปิดแท็บปลั๊กอิน JS/WASM?**  
  เปิดหน้า YTForge → เลื่อนลงเปิดสวิตช์ **โหมดนักพัฒนา (ปลั๊กอิน & ตรวจสอบ)** แท็บ `Settings | Plugins | Inspector` จะแสดงกลับมาทันที
