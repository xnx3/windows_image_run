@echo off
setlocal

rem Always operate from the portable package root, not from the shell's
rem current directory. This keeps all relative runtime paths stable when
rem the user double-clicks this file from Explorer.
cd /d "%~dp0"

set "ROOT=%CD%"
set "LAUNCHER_EXE=%ROOT%\windows-image-run-launcher.exe"
set "DEBUG_EXE=%ROOT%\target\debug\windows-image-run-launcher.exe"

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

rem In a packaged release, the launcher exe should sit next to this bat file.
rem In the source tree, build the debug exe and copy it to the root before
rem starting. The launcher derives the portable root from its own exe path,
rem so running target\debug\windows-image-run-launcher.exe directly would
rem incorrectly treat target\debug as the package root.
if exist "%LAUNCHER_EXE%" (
  start "" "%LAUNCHER_EXE%"
  goto :done
)

where cargo >nul 2>nul
if errorlevel 1 (
  echo [ERROR] windows-image-run-launcher.exe was not found, and cargo is not available.
  echo Build the launcher first or place the release exe next to restart.bat.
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

start "" "%LAUNCHER_EXE%"

:done
echo [Windows Image Run] start command submitted.
endlocal
