@echo off
REM Double-click to start Whisper Screen Tools in the background.
REM Stop it from the tray icon -> "Stop Whisper".
if not exist "%~dp0bin\whisper-tool.exe" (
  echo bin\whisper-tool.exe is missing. Run install.ps1 first, see README.md.
  pause
  exit /b 1
)
start "" "%~dp0bin\whisper-tool.exe"
