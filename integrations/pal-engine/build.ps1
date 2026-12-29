param(
    [switch]$Clean
)

# The package Pal Engine installs: the app's own exe, a manifest and the page about Pal Engine.
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $root

if ($Clean) {
    Remove-Item -Recurse -Force dist\pal-engine, ui\dist -ErrorAction SilentlyContinue
}

# Native tools write notices to stderr; Windows PowerShell 5.1 would stop on them, so they
# are judged by their exit code instead.
function Invoke-Native([string]$What, [scriptblock]$Command) {
    $saved = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try { & $Command 2>&1 | ForEach-Object { "$_" } } finally { $ErrorActionPreference = $saved }
    if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

Invoke-Native 'npm ci' { npm ci }
# Builds the page (ui\dist) and the one exe that holds it; no installer.
Invoke-Native 'tauri build' { npx tauri build --no-bundle }

$manifest = Get-Content (Join-Path $PSScriptRoot 'manifest.json') -Raw | ConvertFrom-Json
$version = [string]$manifest.version
$dist = Join-Path $root 'dist\pal-engine'
New-Item -ItemType Directory -Force $dist | Out-Null
$exePath = Join-Path $dist 'OmniAiHub.exe'
Copy-Item (Join-Path $root 'src-tauri\target\release\omni-ai-hub.exe') $exePath -Force

# The exe and the manifest must name the same version (the updater compares the manifest).
# The exe has no console, so its output is read through a pipe (as Pal Engine does).
$info = New-Object System.Diagnostics.ProcessStartInfo $exePath, '--version'
$info.UseShellExecute = $false
$info.RedirectStandardOutput = $true
$probe = [System.Diagnostics.Process]::Start($info)
$exeVersion = $probe.StandardOutput.ReadToEnd().Trim()
$probe.WaitForExit()
if ($exeVersion -ne $version) { throw "Exe version $exeVersion does not match manifest.json version $version" }

Copy-Item (Join-Path $PSScriptRoot 'manifest.json') $dist -Force
# The package is for Pal Engine, so its README is the Pal Engine page.
Copy-Item (Join-Path $PSScriptRoot 'README.md') (Join-Path $dist 'README.md') -Force
Copy-Item (Join-Path $root 'LICENSE') (Join-Path $dist 'LICENSE.txt') -Force

$zipPath = Join-Path $dist "OmniAiHub-PalEngine-$version.zip"
if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
Push-Location $dist
try {
    Compress-Archive -Path @('OmniAiHub.exe', 'manifest.json', 'README.md', 'LICENSE.txt') `
        -DestinationPath $zipPath -CompressionLevel Optimal
} finally {
    Pop-Location
}

$hash = (Get-FileHash $exePath -Algorithm SHA256).Hash.ToLower()
Write-Host ''
Write-Host 'Plugin zip:' $zipPath
Write-Host 'OmniAiHub.exe SHA-256:' $hash
