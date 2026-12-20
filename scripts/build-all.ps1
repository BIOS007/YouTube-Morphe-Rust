# One-command build script for YouTube Morphe Rust (.so + .mpe + .mpp)
param(
    [switch]$SkipRust,
    [switch]$GenerateList
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot

$env:PATH = "C:\Users\Bi\.cargo\bin;$env:PATH"
if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = "C:\Android\Sdk" }
if (-not $env:ANDROID_NDK_HOME) { $env:ANDROID_NDK_HOME = "C:\Android\Sdk\ndk\27.2.12479018" }
$env:ANDROID_NDK_ROOT = $env:ANDROID_NDK_HOME
if (-not $env:JAVA_HOME) { $env:JAVA_HOME = "C:\Program Files\Eclipse Adoptium\jdk-21.0.13.10002-hotspot" }

$LibClangDir = "F:\Dowload\Project\Tools\LibClang\clang\native"
if (-not (Test-Path "$LibClangDir\libclang.dll")) {
    throw "Missing libclang.dll at $LibClangDir. Run: python -m pip install --target F:\Dowload\Project\Tools\LibClang libclang"
}
$env:LIBCLANG_PATH = $LibClangDir
$env:CLANG_PATH = Join-Path $env:ANDROID_NDK_HOME "toolchains\llvm\prebuilt\windows-x86_64\bin\clang.exe"
$ClangInclude = (Get-ChildItem (Join-Path $env:ANDROID_NDK_HOME "toolchains\llvm\prebuilt\windows-x86_64\lib\clang") | Select-Object -First 1 -ExpandProperty FullName).Replace('\', '/') + "/include"
$env:C_INCLUDE_PATH = $ClangInclude

$GradleBat = "C:\Users\Bi\.gradle\wrapper\dists\gradle-9.8.0-bin\3m7h6ceboy5k31n8kzwzuxssm\gradle-9.8.0\bin\gradle.bat"
if (-not (Test-Path $GradleBat)) {
    throw "Gradle 9.8.0 not found at $GradleBat"
}

$SoOut = Join-Path $Root "patches\src\main\resources\ytforge\lib"

if (-not $SkipRust) {
    Write-Host "==> Cross-compiling libytforge.so (arm64-v8a + x86_64)..." -ForegroundColor Cyan
    New-Item -ItemType Directory -Force -Path $SoOut | Out-Null
    Push-Location $Root
    try {
        cargo ndk --platform 26 -t arm64-v8a -t x86_64 -o $SoOut build -p ytforge-loader --release
        if ($LASTEXITCODE -ne 0) { throw "cargo ndk failed ($LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
}

Write-Host "==> Building Morphe patch bundle (.mpp)..." -ForegroundColor Cyan
Push-Location $Root
try {
    $tasks = @(":patches:buildAndroid")
    if ($GenerateList) { $tasks += ":patches:generatePatchesList" }
    & $GradleBat --no-daemon @tasks
    if ($LASTEXITCODE -ne 0) { throw "Gradle build failed ($LASTEXITCODE)" }
} finally {
    Pop-Location
}

Write-Host "==> Built artifacts:" -ForegroundColor Green
Get-ChildItem (Join-Path $Root "patches\build\libs") -Filter "*.mpp" -ErrorAction SilentlyContinue | Select-Object FullName, Length
Get-ChildItem -Recurse $SoOut -Filter "*.so" -ErrorAction SilentlyContinue | Select-Object FullName, Length
