# Whisper tray supervisor.
#
# Runs Whisper Screen Tools in the background with a system-tray icon. The tray
# supervises the Python app, restarts it after crashes within a small restart
# budget, and exposes logs/restart/stop actions without keeping a terminal open.

[CmdletBinding()]
param(
  [string]$Config = "config.yaml",
  [int]$RestartDelaySeconds = 2,
  [switch]$CheckPython
)

$ErrorActionPreference = "Stop"
$script:Root = $PSScriptRoot
if (-not $script:Root) { $script:Root = (Get-Location).Path }
$script:RequiredPythonModules = @(
  "pyperclip", "yaml", "numpy", "sounddevice", "faster_whisper",
  "mss", "PIL", "imageio", "colorama"
)

function Quote-Arg {
  param([string]$Value)
  if ($Value -notmatch '[\s"]') { return $Value }
  return '"' + $Value.Replace('"', '\"') + '"'
}

function Invoke-CapturedProcess {
  param([string]$FilePath, [string[]]$Arguments, [string]$WorkingDirectory)
  $startInfo = New-Object System.Diagnostics.ProcessStartInfo
  $startInfo.FileName = $FilePath
  $startInfo.Arguments = ($Arguments | ForEach-Object { Quote-Arg $_ }) -join " "
  $startInfo.UseShellExecute = $false
  $startInfo.CreateNoWindow = $true
  $startInfo.RedirectStandardOutput = $true
  $startInfo.RedirectStandardError = $true
  if ($WorkingDirectory) { $startInfo.WorkingDirectory = $WorkingDirectory }
  # Python children print UTF-8 (PYTHONIOENCODING), not the console codepage.
  $startInfo.StandardOutputEncoding = [System.Text.Encoding]::UTF8
  $startInfo.StandardErrorEncoding = [System.Text.Encoding]::UTF8
  $process = New-Object System.Diagnostics.Process
  $process.StartInfo = $startInfo
  [void]$process.Start()
  $stdout = $process.StandardOutput.ReadToEnd()
  $stderr = $process.StandardError.ReadToEnd()
  $process.WaitForExit()
  return [pscustomobject]@{ ExitCode = $process.ExitCode; Stdout = $stdout; Stderr = $stderr }
}

function Add-PythonCandidate {
  param(
    [System.Collections.Generic.List[string]]$Candidates,
    [System.Collections.Generic.HashSet[string]]$Seen,
    [string]$Path
  )
  if (-not $Path -or -not (Test-Path -LiteralPath $Path)) { return }
  $fullPath = [System.IO.Path]::GetFullPath($Path)
  if ($Seen.Add($fullPath)) { $Candidates.Add($fullPath) }
}

function Get-PythonCandidates {
  $candidates = New-Object 'System.Collections.Generic.List[string]'
  $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
  $warnings = New-Object 'System.Collections.Generic.List[string]'
  Add-PythonCandidate $candidates $seen (Join-Path $script:Root ".venv\Scripts\python.exe")
  Add-PythonCandidate $candidates $seen (Join-Path $script:Root "venv\Scripts\python.exe")

  $python = Get-Command "python.exe" -ErrorAction SilentlyContinue
  if ($python) { Add-PythonCandidate $candidates $seen $python.Source }

  $py = Get-Command "py.exe" -ErrorAction SilentlyContinue
  if ($py) {
    try {
      $listing = Invoke-CapturedProcess $py.Source @("-0p")
      if ($listing.ExitCode -ne 0) {
        $warnings.Add("py.exe -0p failed: $($listing.Stderr.Trim())")
      } else {
        foreach ($line in ($listing.Stdout -split "`r?`n")) {
          if ($line -match '([A-Za-z]:\\.*?python(?:w)?\.exe)\s*$') {
            Add-PythonCandidate $candidates $seen $Matches[1]
          }
        }
      }
    } catch {
      $warnings.Add("py.exe -0p failed: $($_.Exception.Message)")
    }
  }
  return [pscustomobject]@{ Paths = $candidates.ToArray(); Warnings = $warnings.ToArray() }
}

function Invoke-PythonProbe {
  param([string]$FilePath)
  $imports = [ordered]@{}
  foreach ($module in $script:RequiredPythonModules) { $imports[$module] = $false }
  $names = ($script:RequiredPythonModules | ForEach-Object { '"' + $_ + '"' }) -join ","
  $code = "import importlib.util,json,sys; names=[$names]; imports={name: importlib.util.find_spec(name) is not None for name in names}; print(json.dumps({'version':[sys.version_info.major,sys.version_info.minor],'version_text':sys.version.split()[0],'imports':imports}))"

  try {
    $result = Invoke-CapturedProcess $FilePath @("-c", $code)
    if ($result.ExitCode -ne 0) {
      return [pscustomobject]@{ Passed = $false; Version = "unknown"; Imports = $imports; Reason = "probe exited $($result.ExitCode): $($result.Stderr.Trim())" }
    }
    $payload = $result.Stdout.Trim() | ConvertFrom-Json
  } catch {
    return [pscustomobject]@{ Passed = $false; Version = "unknown"; Imports = $imports; Reason = "probe failed: $($_.Exception.Message)" }
  }

  foreach ($module in $script:RequiredPythonModules) { $imports[$module] = [bool]$payload.imports.$module }
  $versionSupported = ([int]$payload.version[0] -gt 3) -or
    (([int]$payload.version[0] -eq 3) -and ([int]$payload.version[1] -ge 10))
  $missing = @($script:RequiredPythonModules | Where-Object { -not $imports[$_] })
  $problems = @()
  if (-not $versionSupported) { $problems += "Python $($payload.version_text) is below 3.10" }
  if ($missing.Count -gt 0) { $problems += "missing modules: $($missing -join ', ')" }
  return [pscustomobject]@{
    Passed = ($problems.Count -eq 0)
    Version = [string]$payload.version_text
    Imports = $imports
    Reason = $problems -join "; "
  }
}

function Resolve-Python {
  $discovery = Get-PythonCandidates
  $rejections = New-Object 'System.Collections.Generic.List[string]'
  foreach ($warning in $discovery.Warnings) { $rejections.Add($warning) }
  foreach ($path in $discovery.Paths) {
    $probe = Invoke-PythonProbe $path
    if ($probe.Passed) {
      $spec = @{ FilePath = $path; PrefixArgs = @() }
      return [pscustomobject]@{ PythonSpec = $spec; Probe = $probe; Rejections = $rejections.ToArray() }
    }
    $rejections.Add("Python candidate rejected: $path ($($probe.Reason))")
  }
  return [pscustomobject]@{ PythonSpec = $null; Probe = $null; Rejections = $rejections.ToArray() }
}

function Write-PythonCheckResult {
  $resolution = Resolve-Python
  if ($resolution.PythonSpec) {
    $script:PythonCheckExitCode = 0
    [pscustomobject]@{
      ok = $true
      executable = $resolution.PythonSpec.FilePath
      imports = $resolution.Probe.Imports
    } | ConvertTo-Json -Depth 4 -Compress
    return
  }
  $script:PythonCheckExitCode = 1
  $imports = [ordered]@{}
  foreach ($module in $script:RequiredPythonModules) { $imports[$module] = $false }
  [pscustomobject]@{ ok = $false; executable = $null; imports = $imports } |
    ConvertTo-Json -Depth 4 -Compress
}

if ($CheckPython) {
  Write-PythonCheckResult
  exit $script:PythonCheckExitCode
}

# Windows environment blocks can contain both Path and PATH. Windows PowerShell
# 5.1 Start-Process rejects those case-duplicate keys while building a child
# environment, so preserve the effective value under one canonical key.
$pathKeys = @([System.Environment]::GetEnvironmentVariables().Keys | Where-Object { [string]$_ -ieq "Path" })
if ($pathKeys.Count -gt 1) {
  $pathValue = [System.Environment]::GetEnvironmentVariable("Path", "Process")
  foreach ($pathKey in $pathKeys) {
    [System.Environment]::SetEnvironmentVariable([string]$pathKey, $null, "Process")
  }
  if ($null -ne $pathValue) {
    [System.Environment]::SetEnvironmentVariable("Path", $pathValue, "Process")
  }
}

$script:MainPath = Join-Path $script:Root "main.py"
$script:ConfigPath = if ([System.IO.Path]::IsPathRooted($Config)) { $Config } else { Join-Path $script:Root $Config }
$script:LogDir = Join-Path $script:Root "logs"
$script:TrayLog = Join-Path $script:LogDir "whisper-tray.log"
$script:OutLog = Join-Path $script:LogDir "whisper.log"
$script:ErrLog = Join-Path $script:LogDir "whisper.err.log"
$script:RuntimeDir = Join-Path $env:LOCALAPPDATA "WhisperScreenTools"
$script:ShutdownFile = Join-Path $script:RuntimeDir "whisper.shutdown"
$script:InputDeviceFile = Join-Path $script:RuntimeDir "whisper.input_device"

$script:Proc = $null
$script:Adopted = $false
$script:Failed = $false
$script:Stopping = $false
$script:RestartHistory = @()
$script:PythonSpec = $null

if (-not (Test-Path -LiteralPath $script:MainPath)) {
  throw "main.py was not found under $($script:Root). Run this from the Whisper repo root."
}

[void](New-Item -ItemType Directory -Force -Path $script:LogDir)
[void](New-Item -ItemType Directory -Force -Path $script:RuntimeDir)

# Every python child prints device names and log lines as UTF-8.
$env:PYTHONIOENCODING = "utf-8"

function Write-Log {
  param([string]$Message)
  $line = "[{0}] {1}" -f (Get-Date -Format "yyyy-MM-dd HH:mm:ss"), $Message
  try { Add-Content -LiteralPath $script:TrayLog -Value $line -Encoding utf8 } catch { }
}

function Set-PythonSpec {
  $resolution = Resolve-Python
  foreach ($rejection in $resolution.Rejections) { Write-Log $rejection }
  if (-not $resolution.PythonSpec) {
    $detail = if ($resolution.Rejections.Count -gt 0) {
      $resolution.Rejections -join "; "
    } else {
      "no interpreter candidates were found"
    }
    throw "No usable Python 3.10+ interpreter was found: $detail"
  }
  $script:PythonSpec = $resolution.PythonSpec
  Write-Log "Python selected: $($script:PythonSpec.FilePath) (version $($resolution.Probe.Version))"
}

Write-Log "=== Whisper tray starting (root=$($script:Root), config=$($script:ConfigPath)) ==="

$script:SingleInstanceCreated = $false
$script:Mutex = New-Object System.Threading.Mutex($true, "Local\WHISPER_SCREEN_TOOLS_TRAY_SINGLE_INSTANCE", [ref]$script:SingleInstanceCreated)
if (-not $script:SingleInstanceCreated) {
  Write-Log "Another tray instance is already running -> exiting."
  exit 0
}

function Get-ConfigScalar {
  param([string]$Key)
  if (-not (Test-Path -LiteralPath $script:ConfigPath)) { return $null }
  try {
    $pattern = '^\s*' + [regex]::Escape($Key) + '\s*:\s*(.+?)\s*$'
    $match = Select-String -LiteralPath $script:ConfigPath -Pattern $pattern | Select-Object -First 1
    if (-not $match) { return $null }
    $raw = $match.Matches[0].Groups[1].Value -replace '\s+#.*$', ''
    $raw = $raw.Trim().Trim('"').Trim("'")
    if (-not $raw) { return $null }
    return $raw
  } catch {
    Write-Log "Could not parse $Key from config: $($_.Exception.Message)"
    return $null
  }
}

function Resolve-ConfiguredOutputDir {
  $fallback = Join-Path $HOME "Documents\records"

  try {
    $raw = Get-ConfigScalar "output_dir"
    if (-not $raw) { return $fallback }
    if ($raw -eq "~") { return $HOME }
    if ($raw.StartsWith("~/") -or $raw.StartsWith("~\")) {
      return Join-Path $HOME $raw.Substring(2)
    }
    if ([System.IO.Path]::IsPathRooted($raw)) { return $raw }
    return [System.IO.Path]::GetFullPath((Join-Path $script:Root $raw))
  } catch {
    Write-Log "Could not parse output_dir from config: $($_.Exception.Message)"
    return $fallback
  }
}

function Get-ActivityLogPath {
  return Join-Path (Resolve-ConfiguredOutputDir) "activity.log"
}

function Test-RestartBudget {
  param([int]$MaxRestarts = 5, [int]$WindowSeconds = 60)
  $now = Get-Date
  $script:RestartHistory = @($script:RestartHistory | Where-Object { $_ -gt $now.AddSeconds(-$WindowSeconds) })
  $script:RestartHistory += $now
  return ($script:RestartHistory.Count -le $MaxRestarts)
}

function Find-RunningWhisper {
  $rootNeedle = $script:Root.ToLowerInvariant()
  $mainNeedle = $script:MainPath.ToLowerInvariant()
  try {
    $items = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue |
      Where-Object {
        $_.Name -match '^(python|py)\.exe$' -and
        $_.CommandLine -and
        $_.CommandLine.ToLowerInvariant().Contains("main.py") -and
        ($_.CommandLine.ToLowerInvariant().Contains($rootNeedle) -or $_.CommandLine.ToLowerInvariant().Contains($mainNeedle))
      }
    foreach ($item in $items) {
      try { return Get-Process -Id $item.ProcessId -ErrorAction Stop } catch { }
    }
  } catch {
    Write-Log "Process adoption scan failed: $($_.Exception.Message)"
  }
  return $null
}

function Start-Whisper {
  if ($script:PythonSpec -eq $null) { Set-PythonSpec }
  Remove-Item -LiteralPath $script:ShutdownFile -Force -ErrorAction SilentlyContinue

  Set-Content -LiteralPath $script:OutLog -Value "" -Encoding utf8
  Set-Content -LiteralPath $script:ErrLog -Value "" -Encoding utf8

  $env:PYTHONUNBUFFERED = "1"
  $env:WHISPER_SHUTDOWN_FILE = $script:ShutdownFile
  $env:WHISPER_INPUT_DEVICE_FILE = $script:InputDeviceFile

  $args = @($script:PythonSpec.PrefixArgs) + @("-u", $script:MainPath, "--config", $script:ConfigPath)
  $argString = ($args | ForEach-Object { Quote-Arg $_ }) -join " "
  $proc = Start-Process -FilePath $script:PythonSpec.FilePath -ArgumentList $argString `
    -WorkingDirectory $script:Root -NoNewWindow -PassThru `
    -RedirectStandardOutput $script:OutLog -RedirectStandardError $script:ErrLog
  $script:Proc = $proc
  $script:Adopted = $false
  $script:Failed = $false
  Write-Log "Whisper started (pid $($proc.Id))"
}

function Restore-FocusLockFallback {
  if ($script:PythonSpec -eq $null) { Set-PythonSpec }
  $code = @"
from app import focus_lock
try:
    current = focus_lock._get_timeout_ms()
    if current >= focus_lock._LOCK_TIMEOUT_MS:
        focus_lock._set_timeout_ms(focus_lock._WINDOWS_DEFAULT_MS)
except Exception:
    pass
"@
  $args = @($script:PythonSpec.PrefixArgs) + @("-c", $code)
  $argString = ($args | ForEach-Object { Quote-Arg $_ }) -join " "
  try {
    Start-Process -FilePath $script:PythonSpec.FilePath -ArgumentList $argString `
      -WorkingDirectory $script:Root -WindowStyle Hidden -Wait | Out-Null
    Write-Log "Focus-lock fallback cleanup attempted"
  } catch {
    Write-Log "Focus-lock fallback cleanup failed: $($_.Exception.Message)"
  }
}

function Stop-Whisper {
  param([int]$TimeoutSeconds = 12)
  $proc = $script:Proc
  if ($proc -eq $null) { return }

  if ($proc.HasExited) {
    $script:Proc = $null
    return
  }

  Write-Log "Requesting Whisper stop (pid $($proc.Id))"
  try {
    Set-Content -LiteralPath $script:ShutdownFile -Value "stop" -Encoding ascii
  } catch {
    Write-Log "Failed to write shutdown sentinel: $($_.Exception.Message)"
  }

  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  while ((Get-Date) -lt $deadline) {
    try { $proc.Refresh() } catch { }
    if ($proc.HasExited) {
      Write-Log "Whisper stopped cleanly (pid $($proc.Id), code $($proc.ExitCode))"
      $script:Proc = $null
      return
    }
    Start-Sleep -Milliseconds 250
  }

  Write-Log "Whisper did not stop within $TimeoutSeconds seconds -> forcing pid $($proc.Id)"
  try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch { }
  Restore-FocusLockFallback
  $script:Proc = $null
}

function Open-PathOrParent {
  param([string]$Path)
  if (Test-Path -LiteralPath $Path) {
    Start-Process $Path
    return
  }
  $parent = Split-Path -Parent $Path
  if ($parent -and (Test-Path -LiteralPath $parent)) { Start-Process explorer.exe $parent }
}

function Open-Log {
  param([string]$Path)
  if (Test-Path -LiteralPath $Path) { Start-Process notepad.exe $Path } else { Open-PathOrParent $Path }
}

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::SetUnhandledExceptionMode([System.Windows.Forms.UnhandledExceptionMode]::CatchException)
[System.Windows.Forms.Application]::add_ThreadException({ param($s, $e) Write-Log "ThreadException: $($e.Exception.Message)" })

function New-DotIcon {
  param([System.Drawing.Color]$Color)
  $bmp = New-Object System.Drawing.Bitmap 16, 16
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
  $g.Clear([System.Drawing.Color]::Transparent)
  $brush = New-Object System.Drawing.SolidBrush $Color
  $g.FillEllipse($brush, 2, 2, 12, 12)
  $g.Dispose(); $brush.Dispose()
  $icon = [System.Drawing.Icon]::FromHandle($bmp.GetHicon())
  $bmp.Dispose()
  return $icon
}

$script:IconGreen = New-DotIcon ([System.Drawing.Color]::FromArgb(46, 204, 113))
$script:IconYellow = New-DotIcon ([System.Drawing.Color]::FromArgb(241, 196, 15))
$script:IconRed = New-DotIcon ([System.Drawing.Color]::FromArgb(231, 76, 60))

$script:Notify = New-Object System.Windows.Forms.NotifyIcon
$script:Notify.Icon = $script:IconYellow
$script:Notify.Text = "Whisper: starting..."
$script:Notify.Visible = $true

function Show-Balloon {
  param([string]$Title, [string]$Text, [System.Windows.Forms.ToolTipIcon]$Kind = [System.Windows.Forms.ToolTipIcon]::Info)
  try {
    $script:Notify.BalloonTipTitle = $Title
    $script:Notify.BalloonTipText = $Text
    $script:Notify.BalloonTipIcon = $Kind
    $script:Notify.ShowBalloonTip(3500)
  } catch { }
}

# --- Microphone selection ---------------------------------------------------
# The app watches $script:InputDeviceFile and adopts the microphone named
# there while idle, so a switch needs no restart. A missing file means
# "use input_device from config.yaml".

$script:InputDeviceCache = @()
$script:InputDeviceCacheAt = [datetime]::MinValue
$script:InputDeviceCacheSeconds = 15

function Get-InputDevices {
  param([switch]$Refresh)
  $fresh = ((Get-Date) - $script:InputDeviceCacheAt).TotalSeconds -lt $script:InputDeviceCacheSeconds
  if (-not $Refresh -and $fresh -and $script:InputDeviceCache.Count -gt 0) {
    return $script:InputDeviceCache
  }
  try {
    if ($script:PythonSpec -eq $null) { Set-PythonSpec }
    # app.audio_devices imports sounddevice only -- main.py would drag
    # faster-whisper in and stall the menu for seconds.
    $listArgs = @($script:PythonSpec.PrefixArgs) + @("-m", "app.audio_devices")
    $result = Invoke-CapturedProcess -FilePath $script:PythonSpec.FilePath -Arguments $listArgs -WorkingDirectory $script:Root
    if ($result.ExitCode -ne 0) {
      Write-Log "Microphone list failed (exit $($result.ExitCode)): $($result.Stderr.Trim())"
      return @()
    }
    $script:InputDeviceCache = @($result.Stdout | ConvertFrom-Json)
    $script:InputDeviceCacheAt = Get-Date
    return $script:InputDeviceCache
  } catch {
    Write-Log "Microphone list failed: $($_.Exception.Message)"
    return @()
  }
}

function Get-InputOverride {
  if (-not (Test-Path -LiteralPath $script:InputDeviceFile)) { return $null }
  try {
    foreach ($line in @(Get-Content -LiteralPath $script:InputDeviceFile -Encoding UTF8 -ErrorAction Stop)) {
      $selector = $line.Trim()
      if ($selector) { return $selector }
    }
  } catch {
    Write-Log "Could not read microphone override: $($_.Exception.Message)"
  }
  return $null
}

function Set-InputOverride {
  param([string]$Selector)
  try {
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($script:InputDeviceFile, $Selector + "`r`n", $utf8NoBom)
    Write-Log "Tray: microphone override set to '$Selector'"
    Show-Balloon "Microphone" "Voice input switches to: $Selector"
  } catch {
    Write-Log "Could not write microphone override: $($_.Exception.Message)"
    Show-Balloon "Microphone" "Could not switch microphone: $($_.Exception.Message)" ([System.Windows.Forms.ToolTipIcon]::Error)
  }
}

function Clear-InputOverride {
  try {
    Remove-Item -LiteralPath $script:InputDeviceFile -Force -ErrorAction SilentlyContinue
    Write-Log "Tray: microphone override cleared"
    Show-Balloon "Microphone" "Voice input follows config.yaml again."
  } catch {
    Write-Log "Could not clear microphone override: $($_.Exception.Message)"
  }
}

function Get-DefaultInputName {
  param($Devices)
  foreach ($device in $Devices) {
    if ($device.is_default) { return [string]$device.name }
  }
  return ""
}

function Select-UniqueInputNames {
  param($Devices)
  # The same microphone appears once per host API (MME/DirectSound/WASAPI/
  # WDM-KS); the menu offers names and the app re-picks the best host API.
  $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
  $names = New-Object 'System.Collections.Generic.List[string]'
  foreach ($device in $Devices) {
    $name = [string]$device.name
    if (-not $name) { continue }
    if ($seen.Add($name)) { $names.Add($name) }
  }
  return $names
}

function Add-MicMenuItem {
  param([string]$Text, [scriptblock]$Action, [bool]$Checked)
  $item = New-Object System.Windows.Forms.ToolStripMenuItem
  $item.Text = $Text
  $item.Checked = $Checked
  $item.add_Click($Action)
  [void]$script:MicMenu.DropDownItems.Add($item)
}

function Add-MicDeviceItems {
  param($Devices, [string]$Override)
  $defaultName = Get-DefaultInputName $Devices
  foreach ($name in (Select-UniqueInputNames $Devices)) {
    $text = $name
    if ($name -eq $defaultName) { $text = "$name (Windows default)" }
    $handler = { Set-InputOverride $name }.GetNewClosure()
    Add-MicMenuItem $text $handler ($Override -eq $name)
  }
}

function Update-MicrophoneMenu {
  param([switch]$Refresh)
  $script:MicMenu.DropDownItems.Clear()
  $override = Get-InputOverride
  $configured = Get-ConfigScalar "input_device"
  if (-not $configured) { $configured = "system default" }

  Add-MicMenuItem "Follow Windows default" { Set-InputOverride "default" } ($override -eq "default")
  Add-MicMenuItem "Use config.yaml ($configured)" { Clear-InputOverride } ($null -eq $override)
  [void]$script:MicMenu.DropDownItems.Add("-")

  $devices = Get-InputDevices -Refresh:$Refresh
  if ($devices.Count -gt 0) {
    Add-MicDeviceItems $devices $override
  } else {
    $missing = $script:MicMenu.DropDownItems.Add("No microphones detected")
    $missing.Enabled = $false
  }

  [void]$script:MicMenu.DropDownItems.Add("-")
  Add-MicMenuItem "Refresh device list" { Update-MicrophoneMenu -Refresh } $false
}

$menu = New-Object System.Windows.Forms.ContextMenuStrip
$script:StatusItem = $menu.Items.Add("Status: starting")
$script:StatusItem.Enabled = $false
[void]$menu.Items.Add("Open logs folder").add_Click({ Start-Process explorer.exe $script:LogDir })
[void]$menu.Items.Add("Open output folder").add_Click({ Open-PathOrParent (Resolve-ConfiguredOutputDir) })
[void]$menu.Items.Add("-")
$script:MicMenu = New-Object System.Windows.Forms.ToolStripMenuItem
$script:MicMenu.Text = "Microphone"
# Placeholder so the submenu arrow shows before the first open.
[void]$script:MicMenu.DropDownItems.Add("Loading...")
$script:MicMenu.add_DropDownOpening({ Update-MicrophoneMenu })
[void]$menu.Items.Add($script:MicMenu)
[void]$menu.Items.Add("-")
[void]$menu.Items.Add("Log: activity.log").add_Click({ Open-Log (Get-ActivityLogPath) })
[void]$menu.Items.Add("Log: whisper stdout").add_Click({ Open-Log $script:OutLog })
[void]$menu.Items.Add("Log: whisper stderr").add_Click({ Open-Log $script:ErrLog })
[void]$menu.Items.Add("Log: tray").add_Click({ Open-Log $script:TrayLog })
[void]$menu.Items.Add("-")
[void]$menu.Items.Add("Restart Whisper").add_Click({ Invoke-Restart })
[void]$menu.Items.Add("Stop Whisper").add_Click({ Invoke-Stop })
$script:Notify.ContextMenuStrip = $menu
$script:Notify.add_MouseDoubleClick({ Open-Log (Get-ActivityLogPath) })

function Update-TrayState {
  $text = "Whisper: stopped"
  $icon = $script:IconYellow
  if ($script:Failed) {
    $text = "Whisper: failed restart budget"
    $icon = $script:IconRed
  } elseif ($script:Proc -and -not $script:Proc.HasExited) {
    $mode = if ($script:Adopted) { "adopted" } else { "running" }
    $text = "Whisper: $mode pid $($script:Proc.Id)"
    $icon = $script:IconGreen
  } elseif ($script:Stopping) {
    $text = "Whisper: stopping"
    $icon = $script:IconYellow
  }

  if ($text.Length -gt 60) { $text = $text.Substring(0, 60) }
  try {
    $script:Notify.Text = $text
    $script:Notify.Icon = $icon
    $script:StatusItem.Text = "Status: $text"
  } catch { }
}

function Invoke-Restart {
  Write-Log "Tray: restart requested"
  Show-Balloon "Whisper" "Restarting..."
  $script:Stopping = $true
  Stop-Whisper -TimeoutSeconds 12
  $script:Stopping = $false
  $script:RestartHistory = @()
  $script:Failed = $false
  Start-Sleep -Milliseconds 600
  try {
    Start-Whisper
    Show-Balloon "Whisper" "Restarted."
  } catch {
    $script:Failed = $true
    Write-Log "Restart failed: $($_.Exception.Message)"
    Show-Balloon "Whisper: restart failed" $_.Exception.Message ([System.Windows.Forms.ToolTipIcon]::Error)
  }
  Update-TrayState
}

function Invoke-Stop {
  Write-Log "Tray: stop requested"
  $script:Stopping = $true
  Stop-Whisper -TimeoutSeconds 12
  $script:Notify.Visible = $false
  $script:Notify.Dispose()
  Write-Log "=== Whisper tray stopped ==="
  [System.Windows.Forms.Application]::Exit()
}

function Invoke-Tick {
  if ($script:Stopping) { return }
  try {
    if ($script:Proc -eq $null) {
      Update-TrayState
      return
    }

    $script:Proc.Refresh()
    if (-not $script:Proc.HasExited) {
      Update-TrayState
      return
    }

    $code = $script:Proc.ExitCode
    Write-Log "Whisper exited (pid $($script:Proc.Id), code $code)"
    $script:Proc = $null
    $script:Adopted = $false

    if (Test-RestartBudget) {
      Write-Log "Whisper restarting in $RestartDelaySeconds seconds..."
      Show-Balloon "Whisper" "Process exited (code $code), restarting..." ([System.Windows.Forms.ToolTipIcon]::Warning)
      Start-Sleep -Seconds $RestartDelaySeconds
      try { Start-Whisper } catch { Write-Log "Restart failed: $($_.Exception.Message)"; $script:Failed = $true }
    } else {
      $script:Failed = $true
      Write-Log "Whisper exceeded restart budget (5/60s) -> giving up"
      Show-Balloon "Whisper" "Restart budget exceeded. Check logs." ([System.Windows.Forms.ToolTipIcon]::Error)
    }
    Update-TrayState
  } catch {
    Write-Log "tick error: $($_.Exception.Message)"
  }
}

try {
  $existing = Find-RunningWhisper
  if ($existing -and -not $existing.HasExited) {
    $script:Proc = $existing
    $script:Adopted = $true
    Write-Log "Existing Whisper process adopted (pid $($existing.Id))"
    Show-Balloon "Whisper" "Already running; tray adopted pid $($existing.Id)."
  } else {
    Start-Whisper
    Show-Balloon "Whisper started" "Background supervisor is running."
  }
  Update-TrayState
  # Warm the list so the first Microphone menu open does not block the UI.
  [void](Get-InputDevices)
} catch {
  $script:Failed = $true
  Write-Log "FATAL during startup: $($_.Exception.Message)"
  Show-Balloon "Whisper: startup failed" $_.Exception.Message ([System.Windows.Forms.ToolTipIcon]::Error)
  Update-TrayState
}

$script:Timer = New-Object System.Windows.Forms.Timer
$script:Timer.Interval = 1500
$script:Timer.add_Tick({ Invoke-Tick })
$script:Timer.Start()

$null = Register-EngineEvent -SourceIdentifier ([System.Management.Automation.PsEngineEvent]::Exiting) -Action {
  try {
    if ($script:Proc -and -not $script:Proc.HasExited) {
      Set-Content -LiteralPath $script:ShutdownFile -Value "stop" -Encoding ascii
      Start-Sleep -Milliseconds 1200
      if (-not $script:Proc.HasExited) { Stop-Process -Id $script:Proc.Id -Force -ErrorAction SilentlyContinue }
    }
  } catch { }
}

$script:AppContext = New-Object System.Windows.Forms.ApplicationContext
[System.Windows.Forms.Application]::Run($script:AppContext)
