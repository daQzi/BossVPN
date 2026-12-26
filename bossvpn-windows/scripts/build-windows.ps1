$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$WinDir = Resolve-Path (Join-Path $ScriptDir "..")
$RepoRoot = Resolve-Path (Join-Path $WinDir "..")
$CoreDir = Join-Path $RepoRoot "core"
$ResBinDir = Join-Path $WinDir "src-tauri\resources\bin"
$ResOvpnDir = Join-Path $WinDir "src-tauri\resources\openvpn"
$DistDir = Join-Path $WinDir "dist"

Write-Host "==> Preparing resource directories..."
New-Item -ItemType Directory -Force -Path $ResBinDir | Out-Null
New-Item -ItemType Directory -Force -Path $ResOvpnDir | Out-Null
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

# Keep placeholder files clean when staging real binaries
Get-ChildItem -Path $ResBinDir -Exclude ".gitkeep" | Remove-Item -Force -Recurse
Get-ChildItem -Path $ResOvpnDir -Exclude ".gitkeep" | Remove-Item -Force -Recurse

Write-Host "==> Building shared Rust daemon & CLI (release)..."
Push-Location $CoreDir
try {
    cargo build --release -p bossvpnd -p bossvpn-cli
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}

Copy-Item (Join-Path $CoreDir "target\release\bossvpnd.exe") (Join-Path $ResBinDir "bossvpnd.exe") -Force
Copy-Item (Join-Path $CoreDir "target\release\bossvpn.exe") (Join-Path $ResBinDir "bossvpn.exe") -Force

Write-Host "==> Checking local OpenVPN (WinTUN) binaries to bundle..."
$CandidateOvpnDirs = @(
    "C:\Program Files\OpenVPN\bin",
    "C:\Program Files (x86)\OpenVPN\bin"
)
$FoundOvpnDir = $CandidateOvpnDirs | Where-Object { Test-Path (Join-Path $_ "openvpn.exe") } | Select-Object -First 1

if ($FoundOvpnDir) {
    Write-Host "    Bundling OpenVPN from: $FoundOvpnDir"
    Copy-Item (Join-Path $FoundOvpnDir "openvpn.exe") $ResOvpnDir -Force
    Get-ChildItem -Path $FoundOvpnDir -Filter "*.dll" | ForEach-Object {
        Copy-Item $_.FullName $ResOvpnDir -Force
    }
    $WintunCandidates = @(
        "C:\Windows\System32\wintun.dll",
        (Join-Path $FoundOvpnDir "wintun.dll")
    )
    $WintunPath = $WintunCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($WintunPath) {
        Copy-Item $WintunPath (Join-Path $ResOvpnDir "wintun.dll") -Force
    }
} else {
    Write-Warning "OpenVPN binary not found in Program Files. Installer will still build, and users can install OpenVPN 2.6+/WinTUN separately."
    Set-Content -Path (Join-Path $ResOvpnDir "README.txt") -Value "OpenVPN not bundled; install OpenVPN 2.6+ (WinTUN) separately."
}

Write-Host "==> Installing frontend dependencies and building Tauri NSIS installer..."
Push-Location $WinDir
try {
    if (Test-Path (Join-Path $WinDir "package-lock.json")) {
        npm ci
    } else {
        npm install
    }
    if ($LASTEXITCODE -ne 0) {
        throw "npm install failed with exit code $LASTEXITCODE"
    }

    npm run tauri build
    if ($LASTEXITCODE -ne 0) {
        throw "tauri build failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}

$BundleDir = Join-Path $WinDir "src-tauri\target\release\bundle\nsis"
$Installers = Get-ChildItem -Path $BundleDir -Filter "*setup.exe" -ErrorAction SilentlyContinue
if (-not $Installers) {
    throw "No NSIS setup.exe found in $BundleDir"
}

foreach ($exe in $Installers) {
    Copy-Item $exe.FullName (Join-Path $DistDir $exe.Name) -Force
    Write-Host "==> Output: $(Join-Path $DistDir $exe.Name)"
}

Write-Host "==> Windows build completed successfully."
