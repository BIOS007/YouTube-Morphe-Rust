<#
.SYNOPSIS
    สคริปต์เฝ้าโฟลเดอร์และแพตช์ YouTube (.apk/.apkm/.apks/.xapk) อัตโนมัติ (PowerShell 5.1)
.DESCRIPTION
    ตรวจหาไฟล์ YouTube ใหม่ที่วางลงใน WatchDir (ค่าเริ่มต้น: F:\Dowload\YouTube)
    โดยจำ SHA-256 ของไฟล์ที่แพตช์ไปแล้วใน .ytforge-watch-state.json เพื่อไม่ให้แพตช์ซ้ำ
    เมื่อเจอไฟล์ใหม่ที่ดาวน์โหลดเสร็จแล้ว (ขนาดนิ่ง) จะเรียก scripts\patch-youtube.ps1 ให้อัตโนมัติ
    พร้อมจับคู่ MorpheApp/morphe-patches (GmsCore support) + YTForge และตัด ABI ตาม Target
.PARAMETER WatchDir
    โฟลเดอร์ที่ต้องการเฝ้า (ค่าเริ่มต้น: F:\Dowload\YouTube)
.PARAMETER Target
    อุปกรณ์เป้าหมาย: "phone" (arm64-v8a), "mumu" (x86_64), หรือ "universal"
.PARAMETER OutDir
    โฟลเดอร์เก็บไฟล์ APK ที่แพตช์เสร็จ (ค่าเริ่มต้น: .\dist)
.PARAMETER StateFile
    ไฟล์เก็บสถานะ SHA-256 ที่แพตช์แล้ว (ค่าเริ่มต้น: <WatchDir>\.ytforge-watch-state.json)
.PARAMETER PollSeconds
    ช่วงเวลาเช็กโฟลเดอร์เป็นวินาที (เมื่อไม่ได้ใส่ -Once, ค่าเริ่มต้น: 15)
.PARAMETER Once
    ตรวจและแพตช์ 1 รอบแล้วจบ (เหมาะสำหรับตั้ง Windows Task Scheduler หรือกดคลิกเดียว)
.PARAMETER PushToPhone
    ส่งไฟล์ที่แพตช์เสร็จไปยัง /sdcard/Download/ บนมือถือผ่าน ADB (-PushOnly)
.PARAMETER DeviceSerial
    ระบุ Serial หรือ host:port ของอุปกรณ์ ADB
.PARAMETER DryRun
    แสดงรายการไฟล์ที่จะถูกแพตช์โดยไม่รันการแพตช์จริง
.EXAMPLE
    .\scripts\watch-and-patch.ps1 -Once
.EXAMPLE
    .\scripts\watch-and-patch.ps1 -Target phone -PushToPhone
#>
[CmdletBinding()]
param(
    [string]$WatchDir = "F:\Dowload\YouTube",
    [ValidateSet("phone", "mumu", "universal")]
    [string]$Target = "phone",
    [string]$OutDir = "",
    [string]$StateFile = "",
    [int]$PollSeconds = 15,
    [switch]$Once,
    [switch]$PushToPhone,
    [string]$DeviceSerial = "",
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$SupportedExts = @(".apk", ".apkm", ".apks", ".xapk")
$PatchScript = Join-Path $PSScriptRoot "patch-youtube.ps1"
if (-not (Test-Path -LiteralPath $PatchScript)) {
    throw "ไม่พบสคริปต์: $PatchScript"
}

if (-not (Test-Path -LiteralPath $WatchDir)) {
    New-Item -ItemType Directory -Force -Path $WatchDir | Out-Null
}
$WatchDir = (Get-Item -LiteralPath $WatchDir).FullName

if ([string]::IsNullOrWhiteSpace($StateFile)) {
    $StateFile = Join-Path $WatchDir ".ytforge-watch-state.json"
}

function Load-State([string]$Path) {
    $map = @{}
    if (Test-Path -LiteralPath $Path) {
        try {
            $raw = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
            if ($raw -and $raw.processed) {
                foreach ($prop in $raw.processed.PSObject.Properties) {
                    $map[$prop.Name] = $prop.Value
                }
            }
        } catch {
            Write-Host "  [คำเตือน] อ่าน state file ไม่ได้ ($($_.Exception.Message)) -> เริ่มใหม่" -ForegroundColor Yellow
        }
    }
    return $map
}

function Save-State([string]$Path, [hashtable]$Map) {
    $obj = [ordered]@{
        updatedAt = (Get-Date).ToString("o")
        processed = $Map
    }
    $obj | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $Path -Encoding UTF8
}

function Show-Notification([string]$Title, [string]$Body) {
    try {
        Add-Type -AssemblyName System.Windows.Forms -ErrorAction Stop
        Add-Type -AssemblyName System.Drawing -ErrorAction Stop
        $icon = New-Object System.Windows.Forms.NotifyIcon
        $icon.Icon = [System.Drawing.SystemIcons]::Information
        $icon.Visible = $true
        $icon.ShowBalloonTip(5000, $Title, $Body, [System.Windows.Forms.ToolTipIcon]::Info)
        Start-Sleep -Milliseconds 300
        $icon.Dispose()
    } catch {
        # Best-effort only (headless shells ignore toast errors)
    }
}

function Test-FileStable([string]$Path) {
    try {
        $s1 = (Get-Item -LiteralPath $Path).Length
        if ($s1 -le 0) { return $false }
        Start-Sleep -Milliseconds 1500
        $s2 = (Get-Item -LiteralPath $Path).Length
        if ($s1 -ne $s2) { return $false }
        $fs = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::Read)
        $fs.Dispose()
        return $true
    } catch {
        return $false
    }
}

function Invoke-ScanPass {
    param([hashtable]$State)

    $candidates = @(Get-ChildItem -LiteralPath $WatchDir -File -ErrorAction SilentlyContinue |
        Where-Object {
            $ext = $_.Extension.ToLowerInvariant()
            ($SupportedExts -contains $ext) -and
            ($_.Name -match '(?i)youtube') -and
            ($_.Name -notmatch '(?i)ytforge') -and
            ($_.Name -notmatch '(?i)\.(part|crdownload|tmp)$')
        } | Sort-Object LastWriteTime)

    $patchedCount = 0
    foreach ($file in $candidates) {
        if (-not (Test-FileStable -Path $file.FullName)) {
            Write-Host "  [รอ] ไฟล์ยังโหลดไม่เสร็จ: $($file.Name)" -ForegroundColor DarkGray
            continue
        }
        $sha = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($State.ContainsKey($sha)) {
            continue
        }

        Write-Host ""
        Write-Host "==> ตรวจพบไฟล์ใหม่: $($file.Name) (SHA-256: $($sha.Substring(0, 12))...)" -ForegroundColor Cyan
        if ($DryRun) {
            Write-Host "  [DryRun] จะแพตช์ $($file.FullName) -> Target=$Target" -ForegroundColor Yellow
            $patchedCount++
            continue
        }

        $patchArgs = @{
            ApkPath = $file.FullName
            Target  = $Target
        }
        if (-not [string]::IsNullOrWhiteSpace($OutDir)) {
            $patchArgs["OutDir"] = $OutDir
        }
        if ($PushToPhone) {
            $patchArgs["PushOnly"] = $true
        }
        if (-not [string]::IsNullOrWhiteSpace($DeviceSerial)) {
            $patchArgs["DeviceSerial"] = $DeviceSerial
        }

        try {
            & $PatchScript @patchArgs
            $State[$sha] = [ordered]@{
                fileName  = $file.Name
                target    = $Target
                patchedAt = (Get-Date).ToString("o")
                status    = "ok"
            }
            Save-State -Path $StateFile -Map $State
            $patchedCount++
            Show-Notification -Title "YTForge Auto-Patch สำเร็จ!" -Body "แพตช์ $($file.Name) ($Target) เรียบร้อยแล้ว"
        } catch {
            Write-Host "  [ผิดพลาด] แพตช์ $($file.Name) ไม่สำเร็จ: $($_.Exception.Message)" -ForegroundColor Red
            Show-Notification -Title "YTForge Auto-Patch ล้มเหลว" -Body "$($file.Name): $($_.Exception.Message)"
        }
    }
    return $patchedCount
}

Write-Host "==========================================================" -ForegroundColor DarkCyan
Write-Host "  YTForge Auto-Watch Patcher | โฟลเดอร์: $WatchDir" -ForegroundColor Cyan
Write-Host "  เป้าหมาย: $Target | State: $StateFile" -ForegroundColor Cyan
Write-Host "==========================================================" -ForegroundColor DarkCyan

$State = Load-State -Path $StateFile
if ($Once) {
    $n = Invoke-ScanPass -State $State
    Write-Host "สรุปรอบนี้: จัดการ $n ไฟล์" -ForegroundColor Green
    exit 0
}

Write-Host "กำลังเฝ้าโฟลเดอร์ทุกๆ $PollSeconds วินาที (กด Ctrl+C เพื่อหยุด)..." -ForegroundColor Green
while ($true) {
    [void](Invoke-ScanPass -State $State)
    Start-Sleep -Seconds $PollSeconds
}
