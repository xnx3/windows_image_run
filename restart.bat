@echo off
setlocal

rem Always operate from the portable package root, not from the shell's
rem current directory. This keeps all relative runtime paths stable when
rem the user double-clicks this file from Explorer.
cd /d "%~dp0"

set "ROOT=%CD%"
set "LAUNCHER_EXE=%ROOT%\windows-image-run-launcher.exe"
set "DEBUG_EXE=%ROOT%\target\debug\windows-image-run-launcher.exe"
set "SOURCE_MANIFEST=%ROOT%\apps\launcher\Cargo.toml"

echo [Windows Image Run] restarting from:
echo %ROOT%
echo.

rem Stop only processes that belong to this portable package. Matching the
rem command line/root path avoids killing unrelated QEMU or launcher
rem processes from another copied package.
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$root = (Resolve-Path -LiteralPath '.').Path; " ^
  "$escapedRoot = [regex]::Escape($root); " ^
  "$names = @('windows-image-run-launcher','qemu-system-x86_64','qemu-system-x86_64w'); " ^
  "Get-CimInstance Win32_Process | Where-Object { " ^
  "  $names -contains $_.Name.Replace('.exe','') -and " ^
  "  ($_.ExecutablePath -like (Join-Path $root '*') -or $_.CommandLine -match $escapedRoot) " ^
  "} | ForEach-Object { " ^
  "  Write-Host ('Stopping {0} ({1})' -f $_.Name, $_.ProcessId); " ^
  "  Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue " ^
  "}"

rem Give Windows a short moment to release the instance lock and QEMU file
rem handles before starting again.
timeout /t 2 /nobreak >nul

rem 在源码开发目录中，根目录 exe 只是从 target\debug 复制出来的便携包入口。
rem 只要源码存在，就先重新构建并覆盖根目录 exe，避免旧启动器继续使用已经
rem 废弃的 compose/、container-images/、shared/ 等目录合同。
if exist "%SOURCE_MANIFEST%" goto :build_from_source

rem 发布包通常不包含源码，只包含根目录启动器 exe；这种情况下直接启动随包 exe。
if exist "%LAUNCHER_EXE%" goto :start_launcher

echo [ERROR] windows-image-run-launcher.exe was not found, and source tree was not detected.
echo Build the launcher first or place the release exe next to restart.bat.
pause
exit /b 1

:build_from_source
where cargo >nul 2>nul
if errorlevel 1 (
  echo [ERROR] source tree was detected, but cargo is not available.
  echo Install Rust/Cargo or run from a packaged release that contains windows-image-run-launcher.exe.
  pause
  exit /b 1
)

cargo build -p windows-image-run-launcher
if errorlevel 1 (
  echo [ERROR] cargo build failed.
  pause
  exit /b 1
)

copy /y "%DEBUG_EXE%" "%LAUNCHER_EXE%" >nul
if errorlevel 1 (
  echo [ERROR] failed to copy launcher exe to package root.
  pause
  exit /b 1
)

:start_launcher
start "" "%LAUNCHER_EXE%"

:done
echo [Windows Image Run] start command submitted.
endlocal
