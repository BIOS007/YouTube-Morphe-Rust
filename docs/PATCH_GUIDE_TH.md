# คู่มือแพตช์และใช้งาน YTForge v0.3.0 (ฉบับเข้าใจง่าย)

คู่มือนี้อธิบายวิธีแพตช์และใช้งาน **YouTube Morphe + YTForge v0.3.0** ทั้งบนคอม (Windows) และบนมือถือ Android แบบไม่ต้องงงศัพท์เทคนิค พร้อมบอกความจริงเรื่องขนาดไฟล์, RAM, และความเร็วแบบตรงไปตรงมา

---

## 1. เลือกแบบไหนดี? (เปรียบเทียบขนาด / RAM / ความเร็ว)

| ตัวเลือก | ขนาด APK | RAM (`TOTAL PSS`) | พื้นที่บน MuMu (App / Data / Total) | เหมาะกับใคร |
| --- | ---: | ---: | --- | --- |
| **YouTube Morphe + YTForge v0.2.0** (Universal 4 ABIs) | `222.75 MiB` | — | `404 MB` / `199 MB` / `606 MB` | รุ่นเก่า (เก็บทุก ABI ไว้ในไฟล์เดียว) |
| **YouTube Morphe + YTForge v0.3.0** (`-Target phone`, `arm64-v8a`) | **`115.27 MiB`** *(ลดลง **48.25%**)* | *(ดูผลวัดบนเครื่องจริง)* | *(เฉพาะมือถือ `arm64-v8a`)* | มือถือ Android ทั่วไปที่อยากได้หน้าตา YouTube ต้นฉบับ + Morphe + YTForge |
| **YouTube Morphe + YTForge v0.3.0** (`-Target mumu`, `x86_64`) | **`117.48 MiB`** *(ลดลง **47.26%**)* | **`436.7 MiB`** *(Home feed, `447,176 KB`)* / `405.1 MiB` *(หน้า dialog MicroG)* | **`296 MB`** / `4.29 MB` *(Cache `3.58 MB`)* / **`304 MB`** | MuMu Player / Emulator บน Windows |
| **RustForgeYT v1.2.0** *(แอปแยก Pure Rust)* | **`7.94 MiB`** | **`112.3 MB`** *(ประหยัดกว่า 71.7%)* | เล็กมาก | คนที่เน้นเบา ประหยัดพื้นที่และ RAM สูงสุด |

> **หมายเหตุอ้างอิง RAM**: YouTube ทางการ `21.51.370` ใช้ RAM `397.5 MB PSS` (เทียบแล้ว `RustForgeYT v1.2.0` ประหยัด RAM ลง **71.7%** จาก `397.5` เหลือ `112.3 MB PSS`) ส่วนบน MuMu `x86_64` ตัว `YouTube Morphe + YTForge v0.3.0` วัดได้ `405.1 MiB` (`414,776 KB`) ตอนหน้า dialog MicroG และ `436.7 MiB` (`447,176 KB`) ตอนหน้า Home feed (เพราะตัวแอปหลักยังเป็น YouTube ของ Google)

### ความจริงเรื่อง Rust และความเร็ว (ไม่ขายฝัน!)
- ใน **YouTube Morphe + YTForge** ส่วนที่เขียนด้วย Rust คือ **เฉพาะเครื่องยนต์เสริม YTForge เท่านั้น** (DeArrow, Return YouTube Dislike, SponsorBlock, แคช SQLite, ตัวรันปลั๊กอิน QuickJS `.js` / `wasmi` `.wasm`, และโครงสร้าง UI-wire) ซึ่งเริ่มต้นรอบ warm-DB แค่ **`10–19 ms`** *(วัดจริงบน MuMu: `10 ms`, `19 ms`, `10 ms`; สร้างฐานข้อมูลครั้งแรก `183 ms`)* และอ่านข้อมูลซ้ำจากแคช SQLite ได้ทันที
- หน้าจอ YouTube, ฟีด, คอมเมนต์ และตัวเล่นวิดีโอราว **95%** ยังเป็นโค้ด **Java/Kotlin + Litho + `libgoogle3.so`** ของ Google ตามเดิม
- ดังนั้น **YouTube Morphe + YTForge** จะไม่ได้ทำให้ตัวแอป YouTube เบาเท่า `RustForgeYT` — แต่จะให้ **ประสบการณ์ YouTube ต้นฉบับเต็มรูปแบบ + ม็อดจาก Morphe + ส่วนเสริม YTForge** และเมื่อแพตช์แบบ Single-ABI (`phone` / `mumu`) ขนาดไฟล์ APK ลดจาก **`222.75 MiB`** เหลือ **`115.27 MiB`** (`-48.25%`) / **`117.48 MiB`** (`-47.26%`) เลย!

---

## 2. เวอร์ชัน YouTube ที่รองรับ

- ชุดแพตช์ทางการ **`MorpheApp/morphe-patches v2.6.0`** รองรับ YouTube สูงสุดที่ **`21.35.448`** *(หากนำไปรันกับ `21.51.370` จะติด error ที่ `SearchResultsListBottomPaddingFingerprint`)*
- ตัวแพตช์ **`YTForge Rust Loader`** เองแพตช์ได้สะอาดทั้ง **`21.51.370`** และ **`app.morphe.android.youtube` `21.35.448`**
- **คำแนะนำ**: ใช้ไฟล์ฐาน `F:\Dowload\YouTube\YouTube-21.35.448-patches-2.6.0.apk` เพื่อให้ใช้งานร่วมกับ Morphe ได้ครบถ้วน

---

## 3. วิธีแพตช์บนคอม (Windows) — คำสั่งเดียวจบ!

### สิ่งที่ต้องมี
1. **Java 21** (สคริปต์รองรับ `java` ใน `PATH` หรือ `C:\Program Files\Eclipse Adoptium\jdk-21.0.13.10002-hotspot\bin\java.exe`)
2. **`morphe-desktop-2.8.0-all.jar`** อยู่ที่ `F:\Dowload\Project\Tools\Morphe\morphe-desktop-2.8.0-all.jar`
3. ไฟล์ **`patches-0.3.0.mpp`** ใน `patches\build\libs\` *(หากยังไม่มี ให้รัน `.\scripts\build-all.ps1 -GenerateList` ก่อน)*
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

> **สำคัญ**: ตอนนี้ยัง **ไม่มีลิงก์ GitHub สาธารณะ** ของ YTForge ให้กดเพิ่มออนไลน์ใน Morphe Manager ต้องนำเข้าไฟล์ `.mpp` จากเครื่อง (Local Import) เท่านั้น

### ขั้นตอน
1. คัดลอกไฟล์ **`patches-0.3.0.mpp`** ไปไว้ในมือถือ (เช่น `/sdcard/Download/`)
   - **ระวังอย่าเลือกผิดไฟล์**: ห้ามใช้ `patches-0.3.0-javadoc.mpp` หรือ `patches-0.3.0-sources.mpp` ให้ใช้ไฟล์ **`patches-0.3.0.mpp`** เท่านั้น
2. เปิดแอป **Morphe Manager** → ไปที่เมนู **Patches / แหล่งแพตช์ (Patch Sources)** → เลือกเพิ่มแบบ **ไฟล์ในเครื่อง (Local)** → เลือก `patches-0.3.0.mpp`
3. เลือกแอปฐาน **YouTube `21.35.448`** (ไฟล์ APK หรือแพ็กเกจ `app.morphe.android.youtube`)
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
2. **เมนูตั้งค่าใน YouTube**: เปิด YouTube → **ตั้งค่า (Settings)** → **`YTForge Settings & Plugins`** *(หมายเหตุ QA: รายการใน `settings_fragment_cairo.xml` ยังไม่ได้แตะทดสอบสดในรอบ v0.3.0)*

> **ข้อจำกัดที่ทราบใน v0.3.0 (รอแก้ใน v0.3.1)**: ถ้า YouTube **เปิดค้างอยู่เบื้องหลังแล้ว** การส่ง `app.ytforge.ACTION_OPEN_SETTINGS` ผ่านทางลัดแอปจะส่งเข้า `onNewIntent()` ของหน้าเดิม ซึ่งตัวแพตช์ปัจจุบันยังไม่ได้ hook `MainActivity.onNewIntent()` (hook เฉพาะ `Application.onCreate()`) ดังนั้นหากกดทางลัดแล้วหน้าต่างไม่เด้ง ให้ **ปัดปิดแอป YouTube ก่อนแล้วค่อยแตะทางลัด** หรือเปิด **ปุ่มลอย** ชั่วคราวแล้วแตะจากในแอปได้ทันที

### โหมดใช้งานทั่วไป (Simple Mode — ค่าเริ่มต้นใน v0.3.0)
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
  ใช้วิธีกดค้างไอคอนแอป YouTube → ทางลัด **YTForge** ได้เลย *(ถ้าแอปเปิดค้างอยู่ ให้ปัดปิดแอปก่อนเปิดผ่านทางลัด เนื่องจาก v0.3.0 ยังไม่ได้ hook `MainActivity.onNewIntent()`)*
- **แตะทางลัด YTForge แล้วหน้าไม่เปิดทั้งที่เพิ่งสลับออกจาก YouTube?**  
  ข้อจำกัดที่ทราบใน v0.3.0: ปัดปิด YouTube จากหน้า Recent Apps แล้วกดทางลัดอีกครั้ง (หรือใช้ปุ่มลอยซึ่งเปิดได้ทันทีแม้แอปทำงานอยู่) — วางแผนเพิ่ม `onNewIntent()` hook ใน `v0.3.1`
- **บนหน้า Home มีปุ่มลอยบังปกคลิป?**  
  ใน `v0.3.0` ปุ่มลอยถูก **ปิดไว้เป็นค่าเริ่มต้น** แล้ว หากเผลอเปิด สามารถกดค้างที่ปุ่มลอยเพื่อซ่อน หรือเข้าไปปิดในหน้า YTForge ได้ทันที
- **สั่ง `adb install` ลง vivo / OriginOS ไม่ผ่าน?**  
  ให้ใช้ `adb push <ไฟล์.apk> /sdcard/Download/` แล้วเปิดติดตั้งจากแอปจัดการไฟล์บนมือถือแทน
- **ลืมวิธีเปิดแท็บปลั๊กอิน JS/WASM?**  
  เปิดหน้า YTForge → เลื่อนลงเปิดสวิตช์ **โหมดนักพัฒนา (ปลั๊กอิน & ตรวจสอบ)** แท็บ `Settings | Plugins | Inspector` จะแสดงกลับมาทันที
