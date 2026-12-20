<#
.SYNOPSIS
    สคริปต์แพตช์ YouTube + YTForge แบบคำสั่งเดียว (รองรับ APK / APKM / APKS / XAPK บน PowerShell 5.1)
.DESCRIPTION
    ใช้ morphe-desktop-2.8.0-all.jar แพตช์ไฟล์ YouTube (.apk, .apkm, .apks, .xapk) ด้วย patches-*.mpp ของ YTForge
    - หากต้นทางเป็น YouTube ทางการ (com.google.android.youtube) สคริปต์จะจับคู่ MorpheApp/morphe-patches (GmsCore support)
      ให้อัตโนมัติ และสลับไปใช้ --prerelease เมื่อเวอร์ชันใหม่กว่า 21.35.448 เพื่อป้องกันแอปเด้ง
      (FATAL EXCEPTION: DG / PackageVerificationRslt: not allowed)
    - หากต้นทางเป็น app.morphe.android.youtube (แพตช์ Morphe มาแล้ว) จะใส่เฉพาะ YTForge ซ้อนทับ
    - ตัดไลบรารี ABI ที่ไม่ได้ใช้ด้วย --striplibs เพื่อลดขนาด APK อย่างเห็นได้ชัด
.PARAMETER ApkPath
    พาธไฟล์ YouTube ต้นทาง (.apk, .apkm, .apks, .xapk) ไม่ระบุจะตรวจหาใน F:\Dowload\YouTube\ อัตโนมัติ
.PARAMETER Target
    อุปกรณ์เป้าหมาย: "phone" (arm64-v8a), "mumu" (x86_64), หรือ "universal" (เก็บทุก ABI)
.PARAMETER OutDir
    โฟลเดอร์ปลายทางสำหรับเก็บไฟล์ APK ที่แพตช์เสร็จ (ค่าเริ่มต้น: .\dist)
.PARAMETER MppPath
    พาธไฟล์ patches-*.mpp (ไม่ระบุจะเลือกเวอร์ชันล่าสุดใน patches\build\libs\ โดยไม่เอา -javadoc/-sources)
.PARAMETER MorpheSource
    แหล่ง Morphe patches ทางการ (ค่าเริ่มต้น: https://github.com/MorpheApp/morphe-patches)
.PARAMETER Prerelease
    บังคับใช้ --prerelease ของ MorpheApp/morphe-patches (เช่น v2.7.0-dev.10 สำหรับ 21.51.370)
.PARAMETER StableOnly
    ไม่ fallback ไปใช้ --prerelease อัตโนมัติหากรุ่น stable แพตช์ไม่ผ่าน
.PARAMETER PullFromDevice
    ดึงไฟล์ YouTube ที่ติดตั้งอยู่บนมือถือ/MuMu ผ่าน ADB (รองรับ Split APK -> รวมเป็น .apks) มาใช้เป็นต้นทาง
.PARAMETER Install
    สั่งเชื่อมต่อ ADB และติดตั้ง APK อัตโนมัติหลังแพตช์เสร็จ (ไม่ใช้ร่วมกับ -PushOnly)
.PARAMETER PushOnly
    ส่งไฟล์ APK ไปไว้ที่ /sdcard/Download/ ผ่าน ADB แทนการติดตั้งตรง (แนะนำสำหรับ vivo / iQOO OriginOS)
.PARAMETER DeviceSerial
    ระบุ Serial หรือ host:port ของอุปกรณ์ ADB (เช่น 127.0.0.1:16416 หรือ 10CEAU1XEX001B2)
.PARAMETER MorpheJar
    พาธไฟล์ morphe-desktop-2.8.0-all.jar
.PARAMETER KeepReport
    เก็บไฟล์ JSON report จากการแพตช์ไว้ใน OutDir ด้วย
.PARAMETER YtForgeOnly
    (สำหรับนักพัฒนาเท่านั้น) บังคับแพตช์เฉพาะ YTForge บน com.google.android.youtube โดยไม่ใส่ Morphe/GmsCore
.EXAMPLE
    .\scripts\patch-youtube.ps1 -Target phone
.EXAMPLE
    .\scripts\patch-youtube.ps1 -ApkPath "F:\Dowload\YouTube\youtube-21.51.370.apkm" -Target phone -PushOnly
.EXAMPLE
    .\scripts\patch-youtube.ps1 -PullFromDevice -Target phone -PushOnly
#>
[CmdletBinding()]
param(
    [Alias("InputPath")]
    [string]$ApkPath = "",
    [ValidateSet("phone", "mumu", "universal")]
    [string]$Target = "phone",
    [string]$OutDir = "",
    [string]$MppPath = "",
    [string]$MorpheSource = "https://github.com/MorpheApp/morphe-patches",
    [switch]$Prerelease,
    [switch]$StableOnly,
    [switch]$PullFromDevice,
    [switch]$Install,
    [switch]$PushOnly,
    [string]$DeviceSerial = "",
    [string]$MorpheJar = "F:\Dowload\Project\Tools\Morphe\morphe-desktop-2.8.0-all.jar",
    [switch]$KeepReport,
    [switch]$YtForgeOnly
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.IO.Compression.FileSystem

$SupportedExts = @(".apk", ".apkm", ".apks", ".xapk")
$Root = Split-Path -Parent $PSScriptRoot
$DefaultWatchDir = "F:\Dowload\YouTube"
$DefaultApk = Join-Path $DefaultWatchDir "YouTube-21.35.448-patches-2.6.0.apk"
$V020RefBytes = 233570304.0 # 222.75 MiB historical v0.2.0 universal baseline (reference only)
$MaxStableMorpheVersion = [version]"21.35.448"

function Resolve-JavaExe {
    $cmd = Get-Command "java" -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $fallback = "C:\Program Files\Eclipse Adoptium\jdk-21.0.13.10002-hotspot\bin\java.exe"
    if (Test-Path -LiteralPath $fallback) { return $fallback }
    throw "ไม่พบคำสั่ง java ใน PATH และไม่พบที่ $fallback กรุณาติดตั้ง Java 21"
}

function Resolve-AdbExe {
    $cmd = Get-Command "adb" -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $fallback = "C:\Android\Sdk\platform-tools\adb.exe"
    if (Test-Path -LiteralPath $fallback) { return $fallback }
    return $null
}

function Resolve-Aapt2Exe {
    $cmd = Get-Command "aapt2" -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $bt = "C:\Android\Sdk\build-tools"
    if (Test-Path -LiteralPath $bt) {
        $found = Get-ChildItem -LiteralPath $bt -Filter "aapt2.exe" -Recurse -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    return $null
}

function Parse-VersionSafe([string]$Raw) {
    if ([string]::IsNullOrWhiteSpace($Raw)) { return $null }
    if ($Raw -match '(\d+)\.(\d+)\.(\d+)') {
        return [version]("$($Matches[1]).$($Matches[2]).$($Matches[3])")
    }
    return $null
}

function Get-InputPackageInfo([string]$Path, [string]$Aapt2Exe) {
    $ext = [System.IO.Path]::GetExtension($Path).ToLowerInvariant()
    $pkg = ""
    $ver = ""
    $isBundle = ($ext -in @(".apkm", ".apks", ".xapk"))

    if (-not $isBundle -and $Aapt2Exe) {
        $badging = & $Aapt2Exe dump badging $Path 2>$null
        $pkgLine = $badging | Where-Object { $_ -match "^package:\s+" } | Select-Object -First 1
        if ($pkgLine) {
            if ($pkgLine -match "name='([^']+)'") { $pkg = $Matches[1] }
            if ($pkgLine -match "versionName='([^']+)'") { $ver = $Matches[1] }
        }
    } elseif ($isBundle) {
        $tempBase = $null
        $zip = [System.IO.Compression.ZipFile]::OpenRead($Path)
        try {
            $infoEntry = $zip.Entries | Where-Object { $_.FullName -in @("info.json", "manifest.json") } | Select-Object -First 1
            if ($infoEntry) {
                $sr = New-Object System.IO.StreamReader($infoEntry.Open())
                try {
                    $json = $sr.ReadToEnd() | ConvertFrom-Json
                    if ($json.pname) { $pkg = [string]$json.pname }
                    elseif ($json.package_name) { $pkg = [string]$json.package_name }
                    elseif ($json.packageName) { $pkg = [string]$json.packageName }
                    if ($json.release_version) { $ver = [string]$json.release_version }
                    elseif ($json.version_name) { $ver = [string]$json.version_name }
                    elseif ($json.versionName) { $ver = [string]$json.versionName }
                } finally {
                    $sr.Dispose()
                }
            }
            if (([string]::IsNullOrWhiteSpace($pkg) -or [string]::IsNullOrWhiteSpace($ver)) -and $Aapt2Exe) {
                $baseEntry = $zip.Entries | Where-Object { $_.FullName -match '(^|/)base\.apk$' } | Select-Object -First 1
                if ($baseEntry) {
                    $tempBase = Join-Path $env:TEMP ("ytforge-base-" + [guid]::NewGuid().ToString("N") + ".apk")
                    [System.IO.Compression.ZipFileExtensions]::ExtractToFile($baseEntry, $tempBase, $true)
                    $badging = & $Aapt2Exe dump badging $tempBase 2>$null
                    $pkgLine = $badging | Where-Object { $_ -match "^package:\s+" } | Select-Object -First 1
                    if ($pkgLine) {
                        if ([string]::IsNullOrWhiteSpace($pkg) -and $pkgLine -match "name='([^']+)'") { $pkg = $Matches[1] }
                        if ([string]::IsNullOrWhiteSpace($ver) -and $pkgLine -match "versionName='([^']+)'") { $ver = $Matches[1] }
                    }
                }
            }
        } finally {
            $zip.Dispose()
            if ($tempBase -and (Test-Path -LiteralPath $tempBase)) {
                Remove-Item -LiteralPath $tempBase -Force -ErrorAction SilentlyContinue
            }
        }
    }

    if ([string]::IsNullOrWhiteSpace($ver)) {
        $leaf = [System.IO.Path]::GetFileNameWithoutExtension($Path)
        if ($leaf -match '(\d+\.\d+\.\d+)') { $ver = $Matches[1] }
    }
    if ([string]::IsNullOrWhiteSpace($pkg)) {
        $leafLower = [System.IO.Path]::GetFileNameWithoutExtension($Path).ToLowerInvariant()
        if ($leafLower -match 'morphe') { $pkg = "app.morphe.android.youtube" }
        else { $pkg = "com.google.android.youtube" }
    }

    return [PSCustomObject]@{
        PackageName = $pkg
        VersionName = $ver
        VersionObj  = (Parse-VersionSafe $ver)
        IsBundle    = $isBundle
        Extension   = $ext
    }
}

function Resolve-DeviceSerial([string]$AdbExe, [string]$RequestedSerial, [string]$TargetMode) {
    $connectTarget = ""
    if (-not [string]::IsNullOrWhiteSpace($RequestedSerial) -and $RequestedSerial -match ':') {
        $connectTarget = $RequestedSerial
    } elseif ([string]::IsNullOrWhiteSpace($RequestedSerial) -and $TargetMode -eq "mumu") {
        $connectTarget = "127.0.0.1:16416"
    }
    if ($connectTarget -ne "") {
        & $AdbExe connect $connectTarget | Out-Host
    }
    if (-not [string]::IsNullOrWhiteSpace($RequestedSerial)) {
        return $RequestedSerial
    }
    if ($connectTarget -ne "") {
        return $connectTarget
    }
    return ""
}

function Pull-YouTubeFromDevice([string]$AdbExe, [string]$Serial, [string]$DestDir) {
    $adbPrefix = @()
    if (-not [string]::IsNullOrWhiteSpace($Serial)) { $adbPrefix += @("-s", $Serial) }

    $verLine = (& $AdbExe @adbPrefix shell dumpsys package com.google.android.youtube 2>$null |
        Select-String "versionName=" | Select-Object -First 1).Line
    $ver = "unknown"
    if ($verLine -match 'versionName=([^\s]+)') { $ver = $Matches[1] }

    $instLine = (& $AdbExe @adbPrefix shell dumpsys package com.google.android.youtube 2>$null |
        Select-String "installerPackageName=" | Select-Object -First 1).Line
    if ($instLine -and $instLine -match 'morphe\.manager|revanced') {
        Write-Host "  [คำเตือน] YouTube ในเครื่องมี installer=$instLine (อาจเป็นไฟล์ที่แพตช์ไปแล้ว ไม่ใช่ไฟล์ต้นฉบับจาก Play Store!)" -ForegroundColor Yellow
    }

    $pmLines = @(& $AdbExe @adbPrefix shell pm path com.google.android.youtube 2>$null |
        ForEach-Object { ($_ -replace '^package:', '').Trim() } |
        Where-Object { $_ -ne "" })
    if ($pmLines.Count -eq 0) {
        throw "ไม่พบ com.google.android.youtube บนอุปกรณ์ที่เชื่อมต่อ ADB"
    }

    $pullDir = Join-Path $DestDir "pulled"
    New-Item -ItemType Directory -Force -Path $pullDir | Out-Null
    $tmpDir = Join-Path $env:TEMP ("ytforge-pull-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null

    try {
        $pulledFiles = @()
        foreach ($remote in $pmLines) {
            $name = Split-Path -Leaf $remote
            $local = Join-Path $tmpDir $name
            Write-Host "  adb pull $remote -> $name"
            & $AdbExe @adbPrefix pull $remote $local | Out-Host
            if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $local)) {
                throw "ดึงไฟล์ไม่สำเร็จ: $remote"
            }
            $pulledFiles += $local
        }

        if ($pulledFiles.Count -eq 1) {
            $outPath = Join-Path $pullDir "com.google.android.youtube-$ver-pulled.apk"
            Move-Item -LiteralPath $pulledFiles[0] -Destination $outPath -Force
            return $outPath
        } else {
            $outPath = Join-Path $pullDir "com.google.android.youtube-$ver-pulled.apks"
            if (Test-Path -LiteralPath $outPath) { Remove-Item -LiteralPath $outPath -Force }
            $zip = [System.IO.Compression.ZipFile]::Open($outPath, "Create")
            try {
                foreach ($pf in $pulledFiles) {
                    $entryName = Split-Path -Leaf $pf
                    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                        $zip, $pf, $entryName, [System.IO.Compression.CompressionLevel]::NoCompression
                    ) | Out-Null
                }
                $info = $zip.CreateEntry("info.json")
                $sw = New-Object System.IO.StreamWriter($info.Open())
                try {
                    $sw.Write('{"pname":"com.google.android.youtube","release_version":"' + $ver + '"}')
                } finally {
                    $sw.Dispose()
                }
            } finally {
                $zip.Dispose()
            }
            return $outPath
        }
    } finally {
        if (Test-Path -LiteralPath $tmpDir) {
            Remove-Item -LiteralPath $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

function Invoke-MorphePatch {
    param(
        [string]$JavaExe,
        [string]$MorpheJar,
        [string]$InputFile,
        [string]$OutputFile,
        [string]$YtForgeMpp,
        [string]$StripAbi,
        [bool]$StackMorphe,
        [string]$MorpheSrc,
        [bool]$UsePrerelease,
        [string]$ReportFile
    )
    $argsList = @("-jar", $MorpheJar, "patch", "-f")
    if ($StackMorphe) {
        $argsList += @("-p", $MorpheSrc)
        if ($UsePrerelease) {
            $argsList += "--prerelease"
        }
    }
    $argsList += @("-p", $YtForgeMpp)
    if ($StripAbi -ne "") {
        $argsList += @("--striplibs", $StripAbi)
    }
    $argsList += @("-r", $ReportFile, "-o", $OutputFile, $InputFile)

    & $JavaExe @argsList | Out-Host
    return [int]$LASTEXITCODE
}

# --- Resolve Output Directory ---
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

$JavaExe = Resolve-JavaExe
$Aapt2Exe = Resolve-Aapt2Exe
$AdbExe = Resolve-AdbExe

# --- Resolve Input File (-PullFromDevice / -ApkPath / auto-detect) ---
if ($PullFromDevice) {
    if (-not $AdbExe) {
        throw "ไม่พบคำสั่ง adb สำหรับ -PullFromDevice"
    }
    $pullSerial = Resolve-DeviceSerial -AdbExe $AdbExe -RequestedSerial $DeviceSerial -TargetMode $Target
    Write-Host "==> กำลังดึง YouTube จากอุปกรณ์ผ่าน ADB..." -ForegroundColor Cyan
    $ApkPath = Pull-YouTubeFromDevice -AdbExe $AdbExe -Serial $pullSerial -DestDir $OutDir
} elseif ([string]::IsNullOrWhiteSpace($ApkPath)) {
    if (Test-Path -LiteralPath $DefaultApk) {
        $ApkPath = $DefaultApk
    } elseif (Test-Path -LiteralPath $DefaultWatchDir) {
        $auto = Get-ChildItem -LiteralPath $DefaultWatchDir -File |
            Where-Object {
                ($SupportedExts -contains $_.Extension.ToLowerInvariant()) -and
                ($_.Name -match '(?i)youtube') -and
                ($_.Name -notmatch '(?i)ytforge')
            } |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if ($auto) {
            $ApkPath = $auto.FullName
        } else {
            throw "ไม่พบไฟล์ YouTube (.apk/.apkm/.apks/.xapk) ใน $DefaultWatchDir กรุณาระบุ -ApkPath หรือ -PullFromDevice"
        }
    } else {
        throw "ไม่พบไฟล์ YouTube ที่ค่าเริ่มต้น: $DefaultApk กรุณาระบุ -ApkPath ด้วยตนเอง"
    }
}

if (-not (Test-Path -LiteralPath $ApkPath)) {
    throw "ไม่พบไฟล์ต้นทางที่ระบุ: $ApkPath"
}
$ApkItem = Get-Item -LiteralPath $ApkPath
$ApkPath = $ApkItem.FullName
$InputExt = $ApkItem.Extension.ToLowerInvariant()
if ($SupportedExts -notcontains $InputExt) {
    throw "นามสกุลไฟล์ไม่รองรับ: $InputExt (รองรับ .apk, .apkm, .apks, .xapk)"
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

# --- Inspect input package & decide whether to stack MorpheApp/morphe-patches ---
$PkgInfo = Get-InputPackageInfo -Path $ApkPath -Aapt2Exe $Aapt2Exe
$IsStockYouTube = ($PkgInfo.PackageName -eq "com.google.android.youtube")
$StackMorphe = $false
$UsePrerelease = [bool]$Prerelease

if ($IsStockYouTube -and -not $YtForgeOnly) {
    $StackMorphe = $true
    if (-not $UsePrerelease -and $PkgInfo.VersionObj -and ($PkgInfo.VersionObj -gt $MaxStableMorpheVersion) -and -not $StableOnly) {
        $UsePrerelease = $true
    }
} elseif ($IsStockYouTube -and $YtForgeOnly) {
    Write-Host "  [คำเตือนร้ายแรง] กำลังรัน -YtForgeOnly บน com.google.android.youtube โดยไม่มี GmsCore support!" -ForegroundColor Red
    Write-Host "                   แอปจะเด้งด้วย FATAL EXCEPTION: DG / PackageVerificationRslt: not allowed บนเครื่องจริง!" -ForegroundColor Red
}

# --- Map Target -> ABI ---
$StripAbi = ""
$AbiLabel = "universal"
switch ($Target) {
    "phone"     { $StripAbi = "arm64-v8a"; $AbiLabel = "arm64-v8a" }
    "mumu"      { $StripAbi = "x86_64";    $AbiLabel = "x86_64" }
    "universal" { $StripAbi = "";          $AbiLabel = "universal" }
}

$VerLabel = if (-not [string]::IsNullOrWhiteSpace($PkgInfo.VersionName)) { $PkgInfo.VersionName } else { "custom" }
$MorpheTag = ""
if ($StackMorphe) {
    $MorpheTag = if ($UsePrerelease) { "-morphe-dev" } else { "-morphe" }
}
$OutApkName = "YouTube-$VerLabel$MorpheTag-ytforge-$MppVersion-$AbiLabel.apk"
$OutApk = Join-Path $OutDir $OutApkName
$ReportPath = if ($KeepReport) {
    Join-Path $OutDir ("YouTube-$VerLabel$MorpheTag-ytforge-$MppVersion-$AbiLabel.report.json")
} else {
    Join-Path $env:TEMP ("ytforge-report-" + [guid]::NewGuid().ToString("N") + ".json")
}

Write-Host "==========================================================" -ForegroundColor DarkCyan
Write-Host "  YTForge Patcher (v$MppVersion) | เป้าหมาย: $Target ($AbiLabel)" -ForegroundColor Cyan
Write-Host "==========================================================" -ForegroundColor DarkCyan
Write-Host "  ไฟล์ต้นทาง : $ApkPath ($($PkgInfo.Extension))"
Write-Host "  แพ็กเกจ    : $($PkgInfo.PackageName) v$VerLabel"
if ($PkgInfo.IsBundle) {
    Write-Host "  Bundle     : ตรวจพบ Split Bundle ($($PkgInfo.Extension)) -> morphe-desktop จะรวมเป็น APK อัตโนมัติ" -ForegroundColor Cyan
}
if ($StackMorphe) {
    $modeLabel = if ($UsePrerelease) { "pre-release (--prerelease)" } else { "stable" }
    Write-Host "  ชุดแพตช์   : MorpheApp/morphe-patches ($modeLabel) + YTForge v$MppVersion" -ForegroundColor Green
} else {
    Write-Host "  ชุดแพตช์   : YTForge v$MppVersion (ซ้อนทับ $($PkgInfo.PackageName))" -ForegroundColor Green
}
Write-Host "  ไฟล์ .mpp  : $MppPath"
Write-Host "  ไฟล์ปลายทาง: $OutApk"
if ($StripAbi -ne "") {
    Write-Host "  ตัด ABI    : เก็บเฉพาะ $StripAbi (--striplibs $StripAbi)"
} else {
    Write-Host "  ตัด ABI    : ไม่ตัด (Universal - เก็บทุก ABI)"
}
Write-Host ""

Write-Host "==> กำลังรัน morphe-desktop patch..." -ForegroundColor Cyan
$TempMorpheApk = $null
$TempMorpheReport = $null
if ($StackMorphe) {
    # 2-step pipeline required because YTForge v0.4.1+ targets app.morphe.android.youtube ONLY
    # (prevents accidental standalone com.google.android.youtube patching without GmsCore support).
    $TempMorpheApk = Join-Path $env:TEMP ("ytforge-step1-morphe-" + [guid]::NewGuid().ToString("N") + ".apk")
    $TempMorpheReport = Join-Path $env:TEMP ("ytforge-step1-report-" + [guid]::NewGuid().ToString("N") + ".json")

    Write-Host "  [ขั้น 1/2] แพตช์ด้วย MorpheApp/morphe-patches (GmsCore support)..." -ForegroundColor Cyan
    $step1Args = @("-jar", $MorpheJar, "patch", "-f", "-p", $MorpheSource)
    if ($UsePrerelease) { $step1Args += "--prerelease" }
    if ($StripAbi -ne "") { $step1Args += @("--striplibs", $StripAbi) }
    $step1Args += @("-r", $TempMorpheReport, "-o", $TempMorpheApk, $ApkPath)
    & $JavaExe @step1Args | Out-Host
    $Step1Exit = [int]$LASTEXITCODE

    if ($Step1Exit -ne 0 -and -not $UsePrerelease -and -not $StableOnly) {
        Write-Host "  [แจ้งเตือน] Morphe stable แพตช์ v$VerLabel ไม่ผ่าน -> ลองใหม่อีกครั้งด้วย --prerelease..." -ForegroundColor Yellow
        $UsePrerelease = $true
        $MorpheTag = "-morphe-dev"
        $OutApkName = "YouTube-$VerLabel$MorpheTag-ytforge-$MppVersion-$AbiLabel.apk"
        $OutApk = Join-Path $OutDir $OutApkName
        if ($KeepReport) {
            $ReportPath = Join-Path $OutDir ("YouTube-$VerLabel$MorpheTag-ytforge-$MppVersion-$AbiLabel.report.json")
        }
        $step1Args = @("-jar", $MorpheJar, "patch", "-f", "-p", $MorpheSource, "--prerelease")
        if ($StripAbi -ne "") { $step1Args += @("--striplibs", $StripAbi) }
        $step1Args += @("-r", $TempMorpheReport, "-o", $TempMorpheApk, $ApkPath)
        & $JavaExe @step1Args | Out-Host
        $Step1Exit = [int]$LASTEXITCODE
    }

    if ($Step1Exit -ne 0 -or -not (Test-Path -LiteralPath $TempMorpheApk)) {
        throw "ขั้น 1/2 (MorpheApp/morphe-patches) ล้มเหลว (exit code: $Step1Exit)"
    }
    if (Test-Path -LiteralPath $TempMorpheReport) {
        $Step1Rep = Get-Content -LiteralPath $TempMorpheReport -Raw | ConvertFrom-Json
        $Step1Applied = @($Step1Rep.appliedPatches)
        $Step1Failed = @($Step1Rep.failedPatches)
        if (-not $Step1Rep.success -or $Step1Failed.Count -gt 0 -or ($Step1Applied -notcontains "GmsCore support")) {
            throw "ความปลอดภัยขั้น 1/2: Morphe ล้มเหลวหรือไม่มี GmsCore support (applied=$($Step1Applied.Count), failed=$($Step1Failed.Count))"
        }
        Write-Host "  [ขั้น 1/2] ผ่าน! (Morphe applied=$($Step1Applied.Count), GmsCore support=OK)" -ForegroundColor Green
        Remove-Item -LiteralPath $TempMorpheReport -Force -ErrorAction SilentlyContinue
    }

    Write-Host "  [ขั้น 2/2] ซ้อนทับ YTForge v$MppVersion ลง app.morphe.android.youtube..." -ForegroundColor Cyan
    $PatchExit = Invoke-MorphePatch -JavaExe $JavaExe -MorpheJar $MorpheJar -InputFile $TempMorpheApk `
        -OutputFile $OutApk -YtForgeMpp $MppPath -StripAbi $StripAbi `
        -StackMorphe $false -MorpheSrc $MorpheSource -UsePrerelease $false -ReportFile $ReportPath
    Remove-Item -LiteralPath $TempMorpheApk -Force -ErrorAction SilentlyContinue
} else {
    $PatchExit = Invoke-MorphePatch -JavaExe $JavaExe -MorpheJar $MorpheJar -InputFile $ApkPath `
        -OutputFile $OutApk -YtForgeMpp $MppPath -StripAbi $StripAbi `
        -StackMorphe $false -MorpheSrc $MorpheSource -UsePrerelease $false -ReportFile $ReportPath
}

if ($PatchExit -ne 0) {
    throw "morphe-desktop patch ล้มเหลว (exit code: $PatchExit) ดู report ได้ที่: $ReportPath"
}
if (-not (Test-Path -LiteralPath $OutApk)) {
    throw "ไม่พบไฟล์ผลลัพธ์หลังแพตช์เสร็จ: $OutApk"
}

# --- Verify JSON Report (Safety Gate) ---
if (Test-Path -LiteralPath $ReportPath) {
    $Report = Get-Content -LiteralPath $ReportPath -Raw | ConvertFrom-Json
    $Applied = @($Report.appliedPatches)
    $Failed = @($Report.failedPatches)
    Write-Host ""
    Write-Host "  ผลรายงานแพตช์ (YTForge): success=$($Report.success) | applied=$($Applied.Count) | failed=$($Failed.Count)" -ForegroundColor Cyan

    if (-not $Report.success -or $Failed.Count -gt 0) {
        throw "มีแพตช์ที่ล้มเหลว ($($Failed.Count) รายการ) กรุณาตรวจสอบไฟล์รายงาน: $ReportPath"
    }
    if ($Applied -notcontains "YTForge Rust Loader") {
        throw "ไม่พบ 'YTForge Rust Loader' ในรายการแพตช์ที่ทำงาน! ดูรายงาน: $ReportPath"
    }
    if (-not $KeepReport) {
        Remove-Item -LiteralPath $ReportPath -Force -ErrorAction SilentlyContinue
    }
}

# --- Compare sizes BEFORE vs AFTER + SHA-256 ---
$OutItem = Get-Item -LiteralPath $OutApk
$OutSha256 = (Get-FileHash -LiteralPath $OutApk -Algorithm SHA256).Hash.ToLowerInvariant()
$BeforeBytes = [double]$ApkItem.Length
$AfterBytes = [double]$OutItem.Length
$BeforeMiB = [math]::Round($BeforeBytes / 1MB, 2)
$AfterMiB = [math]::Round($AfterBytes / 1MB, 2)
$SavedBytes = $BeforeBytes - $AfterBytes
$SavedMiB = [math]::Round($SavedBytes / 1MB, 2)
$SavedPct = if ($BeforeBytes -gt 0) { [math]::Round(($SavedBytes / $BeforeBytes) * 100.0, 2) } else { 0.0 }
$RefSavedPct = [math]::Round((($V020RefBytes - $AfterBytes) / $V020RefBytes) * 100.0, 2)

# --- Inspect lib/ ABIs inside output APK ---
$AbiStats = @{}
$Zip = [System.IO.Compression.ZipFile]::OpenRead($OutApk)
try {
    foreach ($Entry in $Zip.Entries) {
        if ($Entry.FullName -match '^lib/([^/]+)/') {
            $abi = $Matches[1]
            if (-not $AbiStats.ContainsKey($abi)) { $AbiStats[$abi] = [int64]0 }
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
Write-Host ("  ไฟล์เอาต์พุต       : {0}" -f $OutApk)
Write-Host ("  SHA-256            : {0}" -f $OutSha256)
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

# --- Optional ADB PushOnly (OriginOS) or Install ---
if ($PushOnly -or $Install) {
    Write-Host ""
    if (-not $AdbExe) {
        Write-Host "  [เตือน] ไม่พบคำสั่ง adb ใน PATH หรือ C:\Android\Sdk\platform-tools\adb.exe" -ForegroundColor Yellow
    } else {
        $SerialToUse = Resolve-DeviceSerial -AdbExe $AdbExe -RequestedSerial $DeviceSerial -TargetMode $Target
        $AdbPrefix = @()
        if (-not [string]::IsNullOrWhiteSpace($SerialToUse)) { $AdbPrefix += @("-s", $SerialToUse) }

        if ($PushOnly) {
            Write-Host "==> กำลังส่งไฟล์เข้า /sdcard/Download/$OutApkName ..." -ForegroundColor Cyan
            & $AdbExe @AdbPrefix push $OutApk "/sdcard/Download/$OutApkName"
            if ($LASTEXITCODE -eq 0) {
                Write-Host "  ส่งไฟล์สำเร็จ! เปิดแอปจัดการไฟล์ -> Download -> แตะติดตั้งได้เลย" -ForegroundColor Green
            } else {
                Write-Host "  [เตือน] adb push ไม่สำเร็จ (exit code: $LASTEXITCODE)" -ForegroundColor Yellow
            }
        } else {
            Write-Host "==> กำลังเชื่อมต่อ ADB และติดตั้ง..." -ForegroundColor Cyan
            & $AdbExe @AdbPrefix install -r $OutApk
            if ($LASTEXITCODE -ne 0) {
                Write-Host "  [เตือน] adb install ไม่สำเร็จ (บน vivo/iQOO OriginOS อาจบล็อกติดตั้งตรง ลองใช้ -PushOnly แทน)" -ForegroundColor Yellow
            } else {
                Write-Host "  ติดตั้งสำเร็จแล้ว!" -ForegroundColor Green
            }
        }
    }
}

# --- Thai Next Steps ---
Write-Host ""
Write-Host "==========================================================" -ForegroundColor DarkCyan
Write-Host "  ขั้นตอนถัดไป" -ForegroundColor Cyan
Write-Host "==========================================================" -ForegroundColor DarkCyan
if ($Target -eq "phone") {
    Write-Host "  1. ส่งไฟล์ไปมือถือ (vivo/iQOO OriginOS แนะนำ push แทน install ตรง):"
    Write-Host "     adb push `"$OutApk`" /sdcard/Download/$OutApkName"
    Write-Host "  2. หมายเหตุสำคัญ: หากในเครื่องเคยมี app.morphe.android.youtube จากแหล่งอื่น (ลายเซ็นคนละชุด)" -ForegroundColor Yellow
    Write-Host "     ให้ถอนตัวเก่าออก 1 ครั้งก่อนแตะติดตั้งไฟล์ใหม่นี้" -ForegroundColor Yellow
    Write-Host "  3. อย่าลืมมี GmsCore (app.revanced.android.gms) หรือ MicroG RE 7.6.2 ในเครื่องเพื่อล็อกอิน"
    $NextNum = 4
} elseif ($Target -eq "mumu") {
    Write-Host "  1. ติดตั้งลง MuMu Player:"
    Write-Host "     adb connect 127.0.0.1:16416"
    Write-Host "     adb -s 127.0.0.1:16416 install -r `"$OutApk`""
    $NextNum = 2
} else {
    Write-Host "  1. ไฟล์นี้เป็นแบบ Universal (ใหญ่กว่าปกติ) แนะนำใช้ -Target phone หรือ -Target mumu สำหรับใช้งานจริง"
    $NextNum = 2
}
Write-Host "  $NextNum. เปิด YTForge ได้จากทางลัดแอป (กดค้างไอคอน) หรือ Settings -> YTForge Settings & Plugins"
Write-Host "  คู่มือภาษาไทยฉบับเต็ม: docs\PATCH_GUIDE_TH.md" -ForegroundColor Cyan
Write-Host ""
