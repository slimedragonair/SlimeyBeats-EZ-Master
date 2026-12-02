@echo off
setlocal
cd /d "%~dp0rust" || exit /b 1
rem Cargo skips fresh work and refreshes stale binaries after a source update.
cargo build --locked --release --bin slimeybeats-ez-master-live --target-dir target
if errorlevel 1 exit /b 1
start "" "target\release\slimeybeats-ez-master-live.exe" %*
