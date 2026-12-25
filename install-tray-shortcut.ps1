# Creates shortcuts for Whisper Screen Tools on the desktop, in the Start menu and in Quick Launch.
#
# Run once:  powershell -NoProfile -ExecutionPolicy Bypass -File .\install-tray-shortcut.ps1
[CmdletBinding()]
param(
  # Name of the shortcuts. This is the text to search for in the Start menu.
  [string]$Name = "Whisper Tray"
)

$ErrorActionPreference = "Stop"

$program = Join-Path $PSScriptRoot "bin\whisper-tool.exe"
if (-not (Test-Path -LiteralPath $program)) {
  throw "$program is missing. Run install.ps1 first."
}

$folders = @(
  [Environment]::GetFolderPath("Desktop")
  Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
  Join-Path $env:APPDATA "Microsoft\Internet Explorer\Quick Launch"
)

# WScript.Shell would need fewer lines, but it does not keep all letters of a path.
$shell = New-Object -ComObject Shell.Application
Write-Host "Created shortcuts:"
foreach ($folder in $folders) {
  $file = Join-Path $folder "$Name.lnk"
  New-Item -ItemType Directory -Path $folder -Force | Out-Null
  # An empty file is a shortcut without a target.
  New-Item -ItemType File -Path $file -Force | Out-Null
  $shortcut = $shell.Namespace($folder).ParseName("$Name.lnk").GetLink
  $shortcut.Path = $program
  $shortcut.WorkingDirectory = $PSScriptRoot
  $shortcut.SetIconLocation($program, 0)
  $shortcut.Description = "Dictation, voice commands and screen capture"
  $shortcut.Save()
  Write-Host "  $file"
}
Write-Host "Start '$Name' from the desktop or the Start menu."
