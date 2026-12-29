@echo off
rem Builds Mugen and starts it. The window stays open if that fails, so the error can be read.
cd /d "%~dp0"
cargo run --release
if errorlevel 1 pause
