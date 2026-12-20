<#
.SYNOPSIS
    สคริปต์แพตช์ YouTube + YTForge แบบคำสั่งเดียว (รองรับ Windows PowerShell 5.1)
.DESCRIPTION
    ใช้ morphe-desktop-2.8.0-all.jar แพตช์ไฟล์ YouTube APK ด้วยไฟล์ patches-*.mpp ของ YTForge
    พร้อมตัดไลบรารี ABI ที่ไม่ได้ใช้ (--striplibs) เพื่อลดขนาด APK อย่างเห็นได้ชัด
    รองรับเป้าหมาย: phone (arm64-v8a), mumu (x86_64), universal (เก็บทุก ABI)
.PARAMETER ApkPath
    พาธไฟล์ YouTube APK ต้นทาง (ไม่ระบุจะตรวจหา F:\Dowload\YouTube\YouTube-21.35.448-patches-2.6.0.apk อัตโนมัติ)
.PARAMETER Target
    อุปกรณ์เป้าหมาย: "phone" (arm64-v8a), "mumu" (x86_64), หรือ "universal" (เก็บทุก ABI)
.PARAMETER OutDir
    โฟลเดอร์ปลายทางสำหรับเก็บไฟล์ APK ที่แพตช์เสร็จ (ค่าเริ่มต้น: .\dist)
.PARAMETER MppPath
    พาธไฟล์ patches-*.mpp (ไม่ระบุจะเลือกเวอร์ชันล่าสุดใน patches\build\libs\ โดยไม่เอา -javadoc/-sources)
.PARAMETER Install
    สั่งเชื่อมต่อ ADB และติดตั้ง APK อัตโนมัติหลังแพตช์เสร็จ
.PARAMETER DeviceSerial
    ระบุ Serial หรือ host:port ของอุปกรณ์ ADB (เช่น 127.0.0.1:16416 หรือ 10CEAU1XEX001B2)
.PARAMETER MorpheJar
    พาธไฟล์ morphe-desktop-2.8.0-all.jar
.EXAMPLE
    .\scripts\patch-youtube.ps1 -Target phone
.EXAMPLE
    .\scripts\patch-youtube.ps1 -Target mumu -Install
#>
[CmdletBinding()]
param(
    [string]$ApkPath = "",
    [ValidateSet("phone", "mumu", "universal")]
    [string]$Target = "phone",
    [string]$OutDir = "",
    [string]$MppPath = "",
    [switch]$Install,
    [string]$DeviceSerial = "",
    [string]$MorpheJar = "F:\Dowload\Project\Tools\Morphe\morphe-desktop-2.8.0-all.jar"
)

$ErrorActionPreference = "Stop"

# --- Resolve project paths ---
$Root = Split-Path -Parent $PSScriptRoot
$DefaultApk = "F:\Dowload\YouTube\YouTube-21.35.448-patches-2.6.0.apk"
$V020RefBytes = 233570304.0 # 222.75 MiB historical v0.2.0 universal baseline (reference only)

if ([string]::IsNullOrWhiteSpace($ApkPath)) {
    if (Test-Path -LiteralPath $DefaultApk) {
        $ApkPath = $DefaultApk
    } else {
        throw "ไม่พบไฟล์ YouTube APK ที่ค่าเริ่มต้น: $DefaultApk กรุณาระบุ -ApkPath ด้วยตนเอง"
    }
}
if (-not (Test-Path -LiteralPath $ApkPath)) {
    throw "ไม่พบไฟล์ APK ที่ระบุ: $ApkPath"
}
$ApkItem = Get-Item -LiteralPath $ApkPath
$ApkPath = $ApkItem.FullName

if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path $Root "dist"
}
if (-not (Test-Path -LiteralPath $OutDir)) {
    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
}
$OutDir = (Get-Item -LiteralPath $OutDir).FullName

if (-not (Test-Path -LiteralPath $MorpheJar)) {
    throw "ไม่พบ morphe-desktop JAR ที่: $MorpheJar (ระบุใหม่ได้ผ่าน -MorpheJar)"
}

# --- Pick latest patches-*.mpp (exclude javadoc and sources) ---
if ([string]::IsNullOrWhiteSpace($MppPath)) {
    $LibsDir = Join-Path $Root "patches\build\libs"
    if (-not (Test-Path -LiteralPath $LibsDir)) {
        throw "ไม่พบโฟลเดอร์ $LibsDir กรุณารัน .\scripts\build-all.ps1 -GenerateList ก่อน"
    }
    $Candidates = @(Get-ChildItem -LiteralPath $LibsDir -Filter "patches-*.mpp" -File |
        Where-Object { $_.Name -notmatch '-(javadoc|sources)\.mpp$' })
    if ($Candidates.Count -eq 0) {
        throw "ไม่พบไฟล์ patches-*.mpp ใน $LibsDir (ที่ตัด -javadoc/-sources แล้ว) กรุณารัน build-all.ps1 ก่อน"
    }
    $Picked = $Candidates | Sort-Object -Property @{
        Expression = {
            if ($_.BaseName -match '^patches-(\d+)\.(\d+)\.(\d+)') {
                [version]("$($Matches[1]).$($Matches[2]).$($Matches[3])")
            } else {
                [version]"0.0.0"
            }
        }
    }, LastWriteTime -Descending | Select-Object -First 1
    $MppPath = $Picked.FullName
}
if (-not (Test-Path -LiteralPath $MppPath)) {
    throw "ไม่พบไฟล์ .mpp ที่ระบุ: $MppPath"
}
$MppItem = Get-Item -LiteralPath $MppPath
$MppPath = $MppItem.FullName

$MppVersion = "custom"
if ($MppItem.BaseName -match '^patches-(.+)$') {
    $MppVersion = $Matches[1]
}

# --- Locate Java ---
$JavaCmd = Get-Command "java" -ErrorAction SilentlyContinue
if ($JavaCmd) {
    $JavaExe = $JavaCmd.Source
} else {
    $FallbackJava = "C:\Program Files\Eclipse Adoptium\jdk-21.0.13.10002-hotspot\bin\java.exe"
    if (Test-Path -LiteralPath $FallbackJava) {
        $JavaExe = $FallbackJava
    } else {
        throw "ไม่พบคำสั่ง java ใน PATH และไม่พบที่ $FallbackJava กรุณาติดตั้ง Java 21"
    }
}

# --- Locate ADB (only needed if -Install is requested) ---
function Resolve-AdbExe {
    $cmd = Get-Command "adb" -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $fallback = "C:\Android\Sdk\platform-tools\adb.exe"
    if (Test-Path -LiteralPath $fallback) { return $fallback }
    return $null
}

# --- Map Target -> ABI ---
$StripAbi = ""
$AbiLabel = "universal"
switch ($Target) {
    "phone" {
        $StripAbi = "arm64-v8a"
        $AbiLabel = "arm64-v8a"
    }
    "mumu" {
        $StripAbi = "x86_64"
        $AbiLabel = "x86_64"
    }
    "universal" {
        $StripAbi = ""
        $AbiLabel = "universal"
    }
}

# Clean output filename
$BaseStem = $ApkItem.BaseName -replace '-patches-[0-9.]+$', ''
$OutApkName = "$BaseStem-ytforge-$MppVersion-$AbiLabel.apk"
$OutApk = Join-Path $OutDir $OutApkName

Write-Host "==========================================================" -ForegroundColor DarkCyan
Write-Host "  YTForge Patcher (v$MppVersion) | เป้าหมาย: $Target ($AbiLabel)" -ForegroundColor Cyan
Write-Host "==========================================================" -ForegroundColor DarkCyan
Write-Host "  APK ต้นทาง : $ApkPath"
Write-Host "  ไฟล์ .mpp  : $MppPath"
Write-Host "  ไฟล์ปลายทาง: $OutApk"
if ($StripAbi -ne "") {
    Write-Host "  ตัด ABI    : เก็บเฉพาะ $StripAbi (--striplibs $StripAbi)"
} else {
    Write-Host "  ตัด ABI    : ไม่ตัด (Universal - เก็บทุก ABI)"
}
if ($ApkItem.Name -match '21\.51\.370') {
    Write-Host ""
    Write-Host "  [หมายเหตุ] Official MorpheApp/morphe-patches v2.6.0 รองรับสูงสุด 21.35.448" -ForegroundColor Yellow
    Write-Host "             แต่ YTForge Rust Loader เดี่ยวๆ แพตช์ได้ทั้ง 21.51.370 และ 21.35.448" -ForegroundColor Yellow
}
Write-Host ""

# --- Build morphe-desktop arguments ---
$MorpheArgs = @(
    "-jar", $MorpheJar,
    "patch",
    "-f",
    "-p", $MppPath,
    "-o", $OutApk
)
if ($StripAbi -ne "") {
    $MorpheArgs += @("--striplibs", $StripAbi)
}
$MorpheArgs += $ApkPath

Write-Host "==> กำลังรัน morphe-desktop patch..." -ForegroundColor Cyan
& $JavaExe @MorpheArgs
$PatchExit = $LASTEXITCODE
if ($PatchExit -ne 0) {
    throw "morphe-desktop patch ล้มเหลว (exit code: $PatchExit)"
}
if (-not (Test-Path -LiteralPath $OutApk)) {
    throw "ไม่พบไฟล์ผลลัพธ์หลังแพตช์เสร็จ: $OutApk"
}

# --- Compare sizes BEFORE vs AFTER ---
$OutItem = Get-Item -LiteralPath $OutApk
$BeforeBytes = [double]$ApkItem.Length
$AfterBytes = [double]$OutItem.Length
$BeforeMiB = [math]::Round($BeforeBytes / 1MB, 2)
$AfterMiB = [math]::Round($AfterBytes / 1MB, 2)
$SavedBytes = $BeforeBytes - $AfterBytes
$SavedMiB = [math]::Round($SavedBytes / 1MB, 2)
$SavedPct = if ($BeforeBytes -gt 0) { [math]::Round(($SavedBytes / $BeforeBytes) * 100.0, 2) } else { 0.0 }

$RefSavedPct = [math]::Round((($V020RefBytes - $AfterBytes) / $V020RefBytes) * 100.0, 2)

# --- Inspect lib/ ABIs inside output APK ---
Add-Type -AssemblyName System.IO.Compression.FileSystem
$AbiStats = @{}
$Zip = [System.IO.Compression.ZipFile]::OpenRead($OutApk)
try {
    foreach ($Entry in $Zip.Entries) {
        if ($Entry.FullName -match '^lib/([^/]+)/') {
            $abi = $Matches[1]
            if (-not $AbiStats.ContainsKey($abi)) {
                $AbiStats[$abi] = [int64]0
            }
            $AbiStats[$abi] += $Entry.Length
        }
    }
} finally {
    $Zip.Dispose()
}

Write-Host ""
Write-Host "==========================================================" -ForegroundColor Green
Write-Host "  แพตช์เสร็จเรียบร้อย! สรุปขนาดไฟล์ APK" -ForegroundColor Green
Write-Host "==========================================================" -ForegroundColor Green
Write-Host ("  ก่อนแพตช์ (Input) : {0,10:N2} MiB ({1:N0} bytes)" -f $BeforeMiB, $ApkItem.Length)
Write-Host ("  หลังแพตช์ (Output): {0,10:N2} MiB ({1:N0} bytes)" -f $AfterMiB, $OutItem.Length)
if ($SavedBytes -ge 0) {
    Write-Host ("  ลดลงจากไฟล์ต้นทาง : {0,10:N2} MiB (ประหยัด {1:N2}%)" -f $SavedMiB, $SavedPct) -ForegroundColor Green
} else {
    Write-Host ("  ต่างจากไฟล์ต้นทาง : +{0,9:N2} MiB (เพิ่มขึ้น {1:N2}%)" -f [math]::Abs($SavedMiB), [math]::Abs($SavedPct)) -ForegroundColor Yellow
}
Write-Host ("  เทียบ v0.2.0 เต็ม : ลดลง {0:N2}% (ฐานอ้างอิง Universal 222.75 MiB)" -f $RefSavedPct) -ForegroundColor Cyan

Write-Host ""
Write-Host "  ไลบรารีที่อยู่ใน APK (lib/):" -ForegroundColor Cyan
if ($AbiStats.Count -eq 0) {
    Write-Host "    (ไม่พบโฟลเดอร์ lib/)" -ForegroundColor Yellow
} else {
    foreach ($abi in ($AbiStats.Keys | Sort-Object)) {
        $abiMiB = [math]::Round($AbiStats[$abi] / 1MB, 2)
        Write-Host ("    - {0,-12} : {1,6:N2} MiB (ขนาดก่อนบีบอัด)" -f $abi, $abiMiB)
    }
}

# --- Optional ADB install ---
if ($Install) {
    Write-Host ""
    Write-Host "==> กำลังเชื่อมต่อ ADB และติดตั้ง..." -ForegroundColor Cyan
    $AdbExe = Resolve-AdbExe
    if (-not $AdbExe) {
        Write-Host "  [เตือน] ไม่พบคำสั่ง adb ใน PATH หรือ C:\Android\Sdk\platform-tools\adb.exe" -ForegroundColor Yellow
        Write-Host "          กรุณาคัดลอกไฟล์ $OutApk ไปติดตั้งด้วยตนเอง" -ForegroundColor Yellow
    } else {
        $ConnectTarget = ""
        if (-not [string]::IsNullOrWhiteSpace($DeviceSerial) -and $DeviceSerial -match ':') {
            $ConnectTarget = $DeviceSerial
        } elseif ([string]::IsNullOrWhiteSpace($DeviceSerial) -and $Target -eq "mumu") {
            $ConnectTarget = "127.0.0.1:16416"
        }

        if ($ConnectTarget -ne "") {
            Write-Host "  adb connect $ConnectTarget"
            & $AdbExe connect $ConnectTarget
        }

        $SerialToUse = $DeviceSerial
        if ([string]::IsNullOrWhiteSpace($SerialToUse) -and $ConnectTarget -ne "") {
            $SerialToUse = $ConnectTarget
        }

        $AdbInstallArgs = @()
        if (-not [string]::IsNullOrWhiteSpace($SerialToUse)) {
            $AdbInstallArgs += @("-s", $SerialToUse)
        }
        $AdbInstallArgs += @("install", "-r", $OutApk)

        Write-Host ("  รัน: adb " + ($AdbInstallArgs -join " "))
        & $AdbExe @AdbInstallArgs
        if ($LASTEXITCODE -ne 0) {
            Write-Host ""
            Write-Host "  [เตือน] adb install ไม่สำเร็จ (บน vivo OriginOS อาจบล็อกการติดตั้งผ่าน ADB โดยตรง)" -ForegroundColor Yellow
            $PushArgs = @()
            if (-not [string]::IsNullOrWhiteSpace($SerialToUse)) {
                $PushArgs += @("-s", $SerialToUse)
            }
            $PushArgs += @("push", $OutApk, "/sdcard/Download/$OutApkName")
            Write-Host ("  ลองรันคำสั่งนี้แทนเพื่อกดติดตั้งจากแอปจัดการไฟล์: adb " + ($PushArgs -join " ")) -ForegroundColor Cyan
        } else {
            Write-Host "  ติดตั้งสำเร็จแล้ว!" -ForegroundColor Green
        }
    }
}

# --- Thai Next Steps ---
Write-Host ""
Write-Host "==========================================================" -ForegroundColor DarkCyan
Write-Host "  ขั้นตอนถัดไป" -ForegroundColor Cyan
Write-Host "==========================================================" -ForegroundColor DarkCyan
if ($Target -eq "phone") {
    Write-Host "  1. ส่งไฟล์ไปมือถือ:"
    Write-Host "     adb push `"$OutApk`" /sdcard/Download/$OutApkName"
    Write-Host "  2. หมายเหตุ OriginOS (vivo V2352A): แนะนำให้ push ไปไว้ที่ /sdcard/Download/" -ForegroundColor Yellow
    Write-Host "     แล้วเปิดแอปจัดการไฟล์แตะไฟล์ APK เพื่อติดตั้งเอง (จะไม่ติดบล็อกติดตั้งผ่าน ADB)" -ForegroundColor Yellow
    Write-Host "  3. หากใช้แพ็กเกจ app.morphe.android.youtube อย่าลืมติดตั้ง GmsCore หรือ MicroG RE 7.6.2"
    Write-Host "     ให้ตรงชุดเพื่อล็อกอินบัญชี Google"
    $NextNum = 4
} elseif ($Target -eq "mumu") {
    Write-Host "  1. ติดตั้งลง MuMu Player (หรือใช้ลากไฟล์วางในหน้าต่าง MuMu ได้เลย):"
    Write-Host "     adb connect 127.0.0.1:16416"
    Write-Host "     adb -s 127.0.0.1:16416 install -r `"$OutApk`""
    $NextNum = 2
} else {
    Write-Host "  1. ไฟล์นี้เป็นแบบ Universal (เก็บทุก ABI จึงมีขนาดใหญ่กว่าปกติ)"
    Write-Host "     ใช้งานประจำแนะนำเลือก -Target phone (มือถือ) หรือ -Target mumu (MuMu) จะเล็กกว่ามาก"
    $NextNum = 2
}
Write-Host "  $NextNum. เปิดใช้งาน YTForge ได้ 2 ทาง:"
Write-Host "     - กดค้างที่ไอคอนแอป YouTube แล้วแตะทางลัด YTForge"
Write-Host "     - หรือเข้า YouTube -> การตั้งค่า (Settings) -> YTForge Settings & Plugins"
Write-Host "  $($NextNum + 1). ค่าเริ่มต้น v0.3.0 ปิดปุ่มลอยไว้ไม่ให้บังปกคลิป และเปิด Simple Mode (ไร้ศัพท์เทคนิค)"
Write-Host "     ถ้าจะใช้ปลั๊กอิน JS/WASM หรือ Inspector ให้เปิดสวิตช์ 'โหมดนักพัฒนา' ได้ในหน้าตั้งค่า"
Write-Host ""
Write-Host "  คู่มือภาษาไทยฉบับเต็ม: docs\PATCH_GUIDE_TH.md" -ForegroundColor Cyan
Write-Host ""
