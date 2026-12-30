@echo off
rem Builds the Windows installer on this computer: double-click it, or run it in a terminal.
rem The installer comes in the folder "installers". Nothing is published.
setlocal
cd /d "%~dp0"
rem Quicker than the published build, for a slightly bigger file.
set CARGO_PROFILE_RELEASE_LTO=off
set CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16

where npm >nul 2>nul || (echo Node.js is missing: https://nodejs.org & goto failed)
where cargo >nul 2>nul || (echo Rust is missing: https://rustup.rs & goto failed)

rem package-lock.json is newer than what is installed, or nothing is installed yet.
powershell -NoProfile -Command "$have = Get-Item node_modules/.package-lock.json -ErrorAction SilentlyContinue; if (-not $have -or $have.LastWriteTime -lt (Get-Item package-lock.json).LastWriteTime) { exit 1 }"
if errorlevel 1 (
  echo Getting the packages...
  call npm ci || goto failed
)

for /f %%v in ('node -p "require('./src-tauri/tauri.conf.json').version"') do set VERSION=%%v
echo Building Omni AI Hub %VERSION%...
call npx tauri build --bundles nsis || goto failed

if not exist installers mkdir installers
copy /y "src-tauri\target\release\bundle\nsis\Omni AI Hub_%VERSION%_x64-setup.exe" "installers\OmniAiHub_%VERSION%_x64-setup.exe" >nul || goto failed
echo.
echo Ready: %CD%\installers\OmniAiHub_%VERSION%_x64-setup.exe
if not defined CI start "" explorer /select,"%CD%\installers\OmniAiHub_%VERSION%_x64-setup.exe"
if not defined CI pause
exit /b 0

:failed
echo.
echo It was not built. The reason is above.
if not defined CI pause
exit /b 1
