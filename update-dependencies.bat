@echo off
setlocal EnableExtensions
cd /d "%~dp0"

rem Explicit dependency migration, separate from reproducible build.bat.
rem Requires Node 22.22.2+ (22.x), 24.15.0+ (24.x), or 26+.
node -e "const [a,b,c]=process.versions.node.split('.').map(Number);if(!((a===22&&(b>22||b===22&&c>=2))||(a===24&&b>=15)||a>=26)){console.error('Update Node.js before migrating dependencies.');process.exit(1)}"
if errorlevel 1 exit /b 1

rem Generate a genuine npm lockfile without running new dependency scripts.
call npm install --save-dev --save-exact --package-lock-only --ignore-scripts electron@45.7.0 electron-builder@27.0.0-alpha.17 jsdom@31.2.0
if errorlevel 1 exit /b 1
rem Remove obsolete approval; Electron 45 has no npm postinstall hook.
rem Remove the exact key without npm pkg dot-path interpretation.
node -e "const fs=require('node:fs');const p=JSON.parse(fs.readFileSync('package.json'));if(p.allowScripts){delete p.allowScripts['electron@28.3.3'];if(!Object.keys(p.allowScripts).length)delete p.allowScripts;}fs.writeFileSync('package.json',JSON.stringify(p,null,2)+'\n');"
if errorlevel 1 exit /b 1

rem v27 natively supports tar 8, minimatch 11 and asar 4 (glob 14).
rem Pin patched versions within those supported major lines, not across legacy APIs.
call npm pkg set overrides.tar=8.0.5 overrides.minimatch=11.0.12 overrides.glob=14.0.9
if errorlevel 1 exit /b 1
call npm install --package-lock-only --ignore-scripts
if errorlevel 1 exit /b 1
call npm audit --json > dependency-audit.json
call npm audit
if errorlevel 1 (
    echo [ERROR] Audit is not clean. Review dependency-audit.json before releasing.
    exit /b 1
)
call npm ci --ignore-scripts
if errorlevel 1 exit /b 1
rem Explicitly invoke only the pinned Electron binary installer.
node node_modules\electron\install.js
if errorlevel 1 exit /b 1
call npm run check
if errorlevel 1 exit /b 1
call node --test tests/*.test.cjs
if errorlevel 1 exit /b 1
call npm audit
if errorlevel 1 exit /b 1
call npx --no-install electron-builder --win --dir --publish never
if errorlevel 1 exit /b 1
echo Dependency audit, JavaScript tests and unpacked Windows packaging passed.
echo Run build.bat for full installer and Python tests.
exit /b 0
