<#
.SYNOPSIS
    รวม MorpheApp/morphe-patches (.mpp) เข้ากับ YTForge (.mpp) เป็นไฟล์เดียวสำหรับ Morphe Manager
.DESCRIPTION
    เพราะ Morphe Manager 2.12.0 เลือก patch source ได้ทีละ 1 แหล่งต่อรอบ (ปุ่ม radio)
    สคริปต์นี้จะรวม classes.dex (ผ่าน d8), JVM classes, META-INF/morphe/patch-classes,
    extensions/*.mpe และ libytforge.so เข้าเป็น patches-<version>-combined.mpp ไฟล์เดียว
    (ทั้ง MorpheApp/morphe-patches และ YTForge ใช้ไลเซนส์ GPL-3.0-or-later)
#>
[CmdletBinding()]
param(
    [string]$MorpheMpp = "F:\Dowload\Project\Tools\Morphe\morphe-data\patches\MorpheApp-morphe-patches\v2.7.0__patches-2.7.0.mpp",
    [string]$YtForgeMpp = "",
    [string]$OutMpp = "",
    [string]$D8Bat = "C:\Android\Sdk\build-tools\36.0.0\d8.bat",
    [string]$ManifestVersion = "0.5.0"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.IO.Compression.FileSystem

$Root = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($YtForgeMpp)) {
    $LibsDir = Join-Path $Root "patches\build\libs"
    $picked = Get-ChildItem -LiteralPath $LibsDir -Filter "patches-*.mpp" -File |
        Where-Object { $_.Name -notmatch '-(javadoc|sources|combined)\.mpp$' } |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $picked) { throw "ไม่พบ YTForge .mpp ใน $LibsDir" }
    $YtForgeMpp = $picked.FullName
}
if ([string]::IsNullOrWhiteSpace($OutMpp)) {
    $OutMpp = Join-Path $Root "patches\build\libs\patches-$ManifestVersion.mpp"
}
if (-not (Test-Path -LiteralPath $MorpheMpp)) { throw "ไม่พบ Morphe .mpp: $MorpheMpp" }
if (-not (Test-Path -LiteralPath $YtForgeMpp)) { throw "ไม่พบ YTForge .mpp: $YtForgeMpp" }
if (-not (Test-Path -LiteralPath $D8Bat)) { throw "ไม่พบ d8.bat: $D8Bat" }

$TmpDir = Join-Path $env:TEMP ("ytforge-combine-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
    $MorpheDex = Join-Path $TmpDir "morphe.dex"
    $YtForgeDex = Join-Path $TmpDir "ytforge.dex"
    $DexOutDir = Join-Path $TmpDir "dex_out"
    New-Item -ItemType Directory -Force -Path $DexOutDir | Out-Null

    Write-Host "==> Extracting DEX files..." -ForegroundColor Cyan
    $zm = [System.IO.Compression.ZipFile]::OpenRead($MorpheMpp)
    $zy = [System.IO.Compression.ZipFile]::OpenRead($YtForgeMpp)
    try {
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($zm.GetEntry("classes.dex"), $MorpheDex, $true)
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($zy.GetEntry("classes.dex"), $YtForgeDex, $true)

        # Merge META-INF/morphe/patch-classes (keep Morphe header + all Morphe patches + YtForgeLoaderPatchKt)
        $srM = New-Object System.IO.StreamReader($zm.GetEntry("META-INF/morphe/patch-classes").Open())
        $morpheLines = @($srM.ReadToEnd() -split "`r?`n" | Where-Object { $_.Trim() -ne "" })
        $srM.Dispose()

        $mergedPatchClasses = New-Object System.Collections.Generic.List[string]
        $seenClasses = New-Object System.Collections.Generic.HashSet[string]
        foreach ($ln in $morpheLines) {
            if ($seenClasses.Add($ln)) { $mergedPatchClasses.Add($ln) }
        }
        $ytPatchClass = "app.ytforge.patches.YtForgeLoaderPatchKt"
        if ($seenClasses.Add($ytPatchClass)) { $mergedPatchClasses.Add($ytPatchClass) }

        # Build merged classes.dex via d8 (handles both DEX inputs cleanly)
        Write-Host "==> Merging classes.dex via d8..." -ForegroundColor Cyan
        & $D8Bat --release --min-api 26 --output $DexOutDir $MorpheDex $YtForgeDex
        if ($LASTEXITCODE -ne 0) { throw "d8 merge failed (exit $LASTEXITCODE)" }
        $mergedDexFiles = @(Get-ChildItem -LiteralPath $DexOutDir -Filter "classes*.dex" | Sort-Object Name)
        if ($mergedDexFiles.Count -eq 0) { throw "d8 did not emit classes.dex" }
        Write-Host "  Merged DEX count: $($mergedDexFiles.Count)"

        # Write combined .mpp archive
        if (Test-Path -LiteralPath $OutMpp) { Remove-Item -LiteralPath $OutMpp -Force }
        $outZip = [System.IO.Compression.ZipFile]::Open($OutMpp, "Create")
        $addedEntries = New-Object System.Collections.Generic.HashSet[string]

        try {
            # 1. Add merged classes*.dex
            foreach ($df in $mergedDexFiles) {
                if ($addedEntries.Add($df.Name)) {
                    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                        $outZip, $df.FullName, $df.Name, [System.IO.Compression.CompressionLevel]::Optimal
                    ) | Out-Null
                }
            }

            # 2. Add merged META-INF/morphe/patch-classes
            $pcEntryName = "META-INF/morphe/patch-classes"
            $addedEntries.Add($pcEntryName) | Out-Null
            $pcEntry = $outZip.CreateEntry($pcEntryName, [System.IO.Compression.CompressionLevel]::Optimal)
            $swPc = New-Object System.IO.StreamWriter($pcEntry.Open(), (New-Object System.Text.UTF8Encoding($false)))
            $swPc.Write(($mergedPatchClasses -join "`n") + "`n")
            $swPc.Dispose()

            # 3. Copy Morphe entries (skip classes*.dex, patch-classes, and old MANIFEST.MF)
            foreach ($entry in $zm.Entries) {
                $name = $entry.FullName
                if ($name.EndsWith("/")) { continue }
                if ($name -match '^classes\d*\.dex$') { continue }
                if ($name -eq "META-INF/morphe/patch-classes") { continue }
                if ($name -eq "META-INF/MANIFEST.MF") { continue }
                if ($name -match '^META-INF/.*\.(SF|RSA|DSA)$') { continue }
                if ($addedEntries.Add($name)) {
                    $dst = $outZip.CreateEntry($name, [System.IO.Compression.CompressionLevel]::Optimal)
                    $inS = $entry.Open()
                    $outS = $dst.Open()
                    try { $inS.CopyTo($outS) } finally { $inS.Dispose(); $outS.Dispose() }
                }
            }

            # 4. Copy YTForge entries (classes under app/ytforge/, ytforge/lib/, extensions/ytforge-bridge.mpe, kotlin_module)
            foreach ($entry in $zy.Entries) {
                $name = $entry.FullName
                if ($name.EndsWith("/")) { continue }
                if ($name -match '^classes\d*\.dex$') { continue }
                if ($name -eq "META-INF/morphe/patch-classes") { continue }
                if ($name -eq "META-INF/MANIFEST.MF") { continue }
                if ($name -match '^META-INF/.*\.(SF|RSA|DSA)$') { continue }
                if ($name -match '^util/') { continue }
                if ($addedEntries.Add($name)) {
                    $dst = $outZip.CreateEntry($name, [System.IO.Compression.CompressionLevel]::Optimal)
                    $inS = $entry.Open()
                    $outS = $dst.Open()
                    try { $inS.CopyTo($outS) } finally { $inS.Dispose(); $outS.Dispose() }
                }
            }

            # 5. Write clean MANIFEST.MF identifying combined YTForge bundle
            $mfEntry = $outZip.CreateEntry("META-INF/MANIFEST.MF", [System.IO.Compression.CompressionLevel]::Optimal)
            $swMf = New-Object System.IO.StreamWriter($mfEntry.Open(), (New-Object System.Text.UTF8Encoding($false)))
            $mfLines = @(
                "Manifest-Version: 1.0",
                "Name: YTForge Rust Loader Patches",
                "Description: All-in-one bundle combining MorpheApp/morphe-patches v2.7.0 (incl. GmsCore support) + YTForge Rust Loader for 1-tap patching in Morphe Manager.",
                "Version: $ManifestVersion",
                "Source: https://github.com/BIOS007/YouTube-Morphe-Rust",
                "Author: BIOS007 (upstream: MorpheApp/morphe-patches GPL-3.0)",
                "License: GPLv3",
                ""
            )
            $swMf.Write(($mfLines -join "`r`n") + "`r`n")
            $swMf.Dispose()
        } finally {
            $outZip.Dispose()
        }
    } finally {
        $zm.Dispose()
        $zy.Dispose()
    }

    $outItem = Get-Item -LiteralPath $OutMpp
    $sha = (Get-FileHash -LiteralPath $OutMpp -Algorithm SHA256).Hash.ToLowerInvariant()
    Write-Host "==> Combined bundle ready: $($outItem.FullName)" -ForegroundColor Green
    Write-Host "    Size  : $($outItem.Length) B ($([math]::Round($outItem.Length / 1MB, 2)) MiB)"
    Write-Host "    SHA256: $sha"
} finally {
    if (Test-Path -LiteralPath $TmpDir) {
        Remove-Item -LiteralPath $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
