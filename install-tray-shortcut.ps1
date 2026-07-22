# Creates a "Whisper Tray" shortcut so the tray launcher shows up in Windows
# search (Start menu / quick search) as an app, the same way MANGEN Tray does.
#
# The shortcut runs whisper-tray.vbs through wscript.exe, which starts Whisper
# Screen Tools detached in the system tray with no console window.
#
# Run once:  powershell -NoProfile -ExecutionPolicy Bypass -File .\install-tray-shortcut.ps1
[CmdletBinding()]
param(
  # Shortcut display name. Search for this text in the Start menu.
  [string]$Name = "Whisper Tray"
)

$ErrorActionPreference = "Stop"

$root = $PSScriptRoot
if (-not $root) { $root = (Get-Location).Path }

$vbs = Join-Path $root "whisper-tray.vbs"
if (-not (Test-Path -LiteralPath $vbs)) {
  throw "whisper-tray.vbs was not found at $vbs. Run this from the Whisper repo root."
}

$wscript = Join-Path $env:WINDIR "System32\wscript.exe"
$desktop = [Environment]::GetFolderPath('Desktop')
$lnkPath = Join-Path $desktop "$Name.lnk"

$sh = New-Object -ComObject WScript.Shell
$lnk = $sh.CreateShortcut($lnkPath)
$lnk.TargetPath = $wscript
$lnk.Arguments = '"' + $vbs + '"'
$lnk.WorkingDirectory = $root
$lnk.IconLocation = "$wscript,0"
$lnk.Description = "Start Whisper Screen Tools detached in the Windows tray"
$lnk.Save()

Write-Host "Created shortcut: $lnkPath"
Write-Host "  Target : $($lnk.TargetPath) $($lnk.Arguments)"
Write-Host "Search '$Name' in the Start menu to launch Whisper."
