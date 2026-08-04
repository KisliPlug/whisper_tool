$ErrorActionPreference = "Stop"

function Assert-True {
  param([bool]$Condition, [string]$Message)
  if (-not $Condition) { throw "ASSERTION FAILED: $Message" }
}

function Quote-ProcessArgument {
  param([string]$Value)
  return '"' + $Value.Replace('"', '\"') + '"'
}

function Invoke-ChildProcess {
  param([string]$FilePath, [string]$Arguments, $PathOverride = $null)
  $info = New-Object System.Diagnostics.ProcessStartInfo
  $info.FileName = $FilePath
  $info.Arguments = $Arguments
  $info.UseShellExecute = $false
  $info.CreateNoWindow = $true
  $info.RedirectStandardOutput = $true
  $info.RedirectStandardError = $true
  if ($null -ne $PathOverride) { $info.EnvironmentVariables["Path"] = $PathOverride }

  $process = New-Object System.Diagnostics.Process
  try {
    $process.StartInfo = $info
    [void]$process.Start()
    $completed = $process.WaitForExit(5000)
    if (-not $completed) {
      try { $process.Kill() } catch { }
      throw "ASSERTION FAILED: child process did not exit within 5 seconds."
    }
    return [pscustomobject]@{
      ExitCode = $process.ExitCode
      Stdout = $process.StandardOutput.ReadToEnd().Trim()
      Stderr = $process.StandardError.ReadToEnd().Trim()
    }
  } finally { $process.Dispose() }
}

# Given the real tray supervisor and the machine-consumed startup module set
$repoRoot = Split-Path -Parent $PSScriptRoot
$trayScript = Join-Path $repoRoot "whisper-tray.ps1"
Assert-True (Test-Path -LiteralPath $trayScript) "whisper-tray.ps1 was not found."
$requiredModules = @("pyperclip", "yaml", "numpy", "sounddevice", "faster_whisper", "mss", "PIL")
$powershellPath = Join-Path $PSHOME "powershell.exe"
$trayArguments = @(
  "-NoLogo"
  "-NoProfile"
  "-NonInteractive"
  "-ExecutionPolicy Bypass"
  "-File $(Quote-ProcessArgument $trayScript)"
  "-CheckPython"
) -join " "

# When the preflight switch is invoked in an isolated Windows PowerShell child
$baseRun = Invoke-ChildProcess -FilePath $powershellPath -Arguments $trayArguments

# Then the command must return machine-readable preflight data without starting UI
if ($baseRun.ExitCode -ne 0 -and $baseRun.Stderr -match "parameter cannot be found.*CheckPython") {
  throw "ASSERTION FAILED: current whisper-tray.ps1 is missing the required -CheckPython contract. stderr: $($baseRun.Stderr)"
}
Assert-True ($baseRun.ExitCode -eq 0) "-CheckPython exited with code $($baseRun.ExitCode). stdout: $($baseRun.Stdout) stderr: $($baseRun.Stderr)"
Assert-True (-not [string]::IsNullOrWhiteSpace($baseRun.Stdout)) "-CheckPython returned no JSON."
try { $result = $baseRun.Stdout | ConvertFrom-Json } catch {
  throw "ASSERTION FAILED: -CheckPython returned invalid JSON: $($baseRun.Stdout)"
}
Assert-True ($result.ok -eq $true) "preflight JSON did not report ok=true."
Assert-True (-not [string]::IsNullOrWhiteSpace([string]$result.executable)) "preflight JSON did not identify the selected executable."
foreach ($module in $requiredModules) {
  Assert-True ($result.imports.$module -eq $true) "required startup module '$module' is unavailable."
}
Write-Output "PASS: -CheckPython selected $($result.executable) and confirmed $($requiredModules.Count) startup module imports."

# Given interpreter registrations reported by py.exe -0p, classify candidates
$probeCode = @"
import importlib, json, sys
modules = ['$($requiredModules -join "', '")']
imports = {}
for name in modules:
    try:
        importlib.import_module(name)
        imports[name] = True
    except Exception:
        imports[name] = False
print(json.dumps({'version': list(sys.version_info[:3]), 'executable': sys.executable, 'imports': imports}))
"@
$launcher = Get-Command "py.exe" -ErrorAction SilentlyContinue
$candidates = @()
if ($null -ne $launcher) {
  foreach ($line in @(& $launcher.Source -0p 2>$null)) {
    if ($line -match '^\s*-\S+\s+\*?\s*(?<Path>[A-Za-z]:\\.*?python(?:\.exe)?)\s*$') {
      $path = $Matches.Path.Trim()
      if ((Test-Path -LiteralPath $path) -and ($candidates.Path -notcontains $path)) {
        $probe = Invoke-ChildProcess -FilePath $path -Arguments ("-c " + (Quote-ProcessArgument $probeCode))
        if ($probe.ExitCode -eq 0) {
          try { $details = $probe.Stdout | ConvertFrom-Json } catch { $details = $null }
          if ($null -ne $details) {
            $version = [version]("{0}.{1}.{2}" -f $details.version[0], $details.version[1], $details.version[2])
            $complete = $version -ge [version]"3.10" -and (@($requiredModules | Where-Object { $details.imports.$_ -ne $true }).Count -eq 0)
            $candidates += [pscustomobject]@{ Path = $path; Version = $version; Complete = $complete }
          }
        }
      }
    }
  }
}

# When an incomplete candidate is forced first on PATH, run the real fallback path
$incomplete = $candidates | Where-Object { -not $_.Complete } | Select-Object -First 1
$complete = $candidates | Where-Object { $_.Complete } | Select-Object -First 1
if ($null -eq $incomplete -or $null -eq $complete) {
  Write-Output "SKIP: no incomplete+complete py.exe -0p interpreter pair was available for fallback coverage."
  exit 0
}
$forcedPath = "$(Split-Path -Parent $incomplete.Path);$env:Path"
$fallbackRun = Invoke-ChildProcess -FilePath $powershellPath -Arguments $trayArguments -PathOverride $forcedPath
Assert-True ($fallbackRun.ExitCode -eq 0) "forced-PATH preflight exited with code $($fallbackRun.ExitCode). stderr: $($fallbackRun.Stderr)"
try { $fallbackResult = $fallbackRun.Stdout | ConvertFrom-Json } catch {
  throw "ASSERTION FAILED: forced-PATH preflight returned invalid JSON: $($fallbackRun.Stdout)"
}
Assert-True ($fallbackResult.ok -eq $true) "forced-PATH preflight did not report ok=true."
Assert-True ([System.IO.Path]::GetFullPath($fallbackResult.executable) -ne [System.IO.Path]::GetFullPath($incomplete.Path)) "fallback selected incomplete interpreter $($incomplete.Path)."
Assert-True ([System.IO.Path]::GetFullPath($fallbackResult.executable) -eq [System.IO.Path]::GetFullPath($complete.Path)) "fallback selected unexpected interpreter $($fallbackResult.executable); expected $($complete.Path)."
Write-Output "PASS: forced PATH put $($incomplete.Version) first; preflight selected complete $($complete.Version) at $($fallbackResult.executable)."
