@echo off
setlocal EnableExtensions
title GarlicTransfer - Windows build
cd /d "%~dp0"

rem ============================================================================
rem  GarlicTransfer Windows build, like .github/workflows/build.yml.
rem  Output in dist\release: the setup and the portable exe.
rem
rem      build.bat           checks, tests, setup and portable exe
rem      build.bat notest    without the checks and the tests
rem
rem  Requirements: Node.js 22+, Rust (https://rustup.rs) with the Visual Studio
rem  C++ build tools, and Python 3.10+ to fetch the packages of the bundled one.
rem  Tauri downloads NSIS the first time.
rem ============================================================================

set "RUNTESTS=1"
if /i "%~1"=="notest" set "RUNTESTS=0"

for %%T in (node npm cargo python) do (
    where %%T >nul 2>&1 || (
        echo [ERROR] %%T was not found on PATH. See the requirements at the top of this file.
        goto :fail
    )
)
node -e "process.exit(Number(process.versions.node.split('.')[0])>=22?0:1)" || (
    echo [ERROR] Node.js 22 or newer is needed.
    goto :fail
)

echo [BUILD] npm ci
call npm ci || goto :fail

if not exist build\windows-python\python.exe (
    echo [PYTHON] the private Python of the app
    python build\bundle_windows_python.py || goto :fail
)

if "%RUNTESTS%"=="1" (
    call npm run build:ui -- --dev || goto :fail
    call npm run build:resources || goto :fail
    call npm run check || goto :fail
    call npm test || goto :fail
)

echo [BUILD] setup
call npx tauri build --target x86_64-pc-windows-msvc || goto :fail
echo [BUILD] portable exe
node scripts\build-portable.mjs || goto :fail
node scripts\release-files.mjs src-tauri\target\x86_64-pc-windows-msvc\release || goto :fail

echo.
echo   BUILD OK: dist\release
pause
exit /b 0

:fail
echo.
echo   BUILD FAILED - see the message above
pause
exit /b 1
