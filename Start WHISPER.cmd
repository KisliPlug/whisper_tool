@echo off
REM Double-click to start Whisper Screen Tools in the background.
REM Stop it from the tray icon -> "Stop Whisper".
start "" wscript.exe "%~dp0whisper-tray.vbs"
