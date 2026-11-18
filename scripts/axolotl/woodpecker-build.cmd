@echo off
REM Woodpecker Windows build entry (TARGET=windows).
REM Requires a Windows agent with: Rust 1.95, MSYS2 UCRT64 gcc for cubiomes
REM (AXOLOTL_CUBIOMES_CC), NSIS/makensis, Node + pnpm, git submodules.
setlocal
set SQLX_OFFLINE=true
set CARGO_PROFILE_RELEASE_LTO=true

echo ==^> preparing build resources
node scripts\axolotl\prepare-build-resources.mjs --consume --output target\build-resources
if errorlevel 1 exit /b 1

echo ==^> compiling application
node scripts\axolotl\build-desktop.mjs --profile release
if errorlevel 1 exit /b 1

echo ==^> compiling installer UI
node scripts\axolotl\build-desktop.mjs --profile release --installer-only
if errorlevel 1 exit /b 1

echo ==^> packaging NSIS installers + portable zip
node scripts\axolotl\package-windows.mjs --profile release --output target\release-assets\upload
if errorlevel 1 exit /b 1

echo ==^> publishing to Codeberg
node scripts\axolotl\codeberg-release.mjs publish %CI_COMMIT_TAG% target\release-assets\upload
if errorlevel 1 exit /b 1

echo ==^> publishing updater manifest to raw branch
copy /Y target\release-assets\upload\latest.json latest.json
git config user.name "Wisp Release Bot"
git config user.email "release@wisp.local"
git add latest.json
git diff --cached --quiet
if errorlevel 1 (
  git commit -m "chore: update latest.json for %CI_COMMIT_TAG% [skip ci]"
  git pull --rebase "https://SYSTEM-WIN-ZDY:%CODEBERG_TOKEN%@codeberg.org/SYSTEM-WIN-ZDY/Wisp.git" main
  git push "https://SYSTEM-WIN-ZDY:%CODEBERG_TOKEN%@codeberg.org/SYSTEM-WIN-ZDY/Wisp.git" HEAD:main
)

endlocal
