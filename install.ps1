# Builds Whisper Screen Tools on Windows and puts the programs into .\bin. Run it again after every update.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1            with NVIDIA support if there is a card
#   powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 -NoCuda    recognition on the processor only
#
# Has to be there: Rust (https://rustup.rs) and Visual Studio 2022 or its Build Tools with "Desktop development
# with C++". Other build tools are downloaded into %LOCALAPPDATA%\WhisperScreenTools, compared with their SHA-256
# and used from there. cargo keeps its packages in its usual folder. Nothing is installed, no system setting is
# changed.
[CmdletBinding()]
param([switch]$NoCuda)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"
# The progress bar of Windows PowerShell makes large downloads many times slower.
$ProgressPreference = "SilentlyContinue"
# cargo reads this variable. Windows PowerShell knows only the proxy in the settings of Windows.
if ($env:HTTPS_PROXY) { [Net.WebRequest]::DefaultWebProxy = New-Object Net.WebProxy $env:HTTPS_PROXY }
Add-Type -AssemblyName System.IO.Compression.FileSystem

$root = $PSScriptRoot
$programs = Join-Path $root "bin"
$build = Join-Path $root "target"
# build.cmd reads the variable too. It is for folders whose path is too long for the compilers.
$engineBuild = if ($env:ENGINE_TARGET) { $env:ENGINE_TARGET } else { $build }
# A new number for new versions of the tools below, so that old and new ones never mix.
$toolchain = Join-Path $env:LOCALAPPDATA "WhisperScreenTools\toolchain-1"

$libclang = @{
  Url    = "https://files.pythonhosted.org/packages/0b/2d/3f480b1e1d31eb3d6de5e3ef641954e5c67430d5ac93b7fa7e07589576c7/libclang-18.1.1-py2.py3-none-win_amd64.whl"
  Sha256 = "4dd2d3b82fab35e2bf9ca717d7b63ac990a3519c7e312f19fa8e86dcc712f7fb"
}
$ffmpeg = @{
  Url    = "https://files.pythonhosted.org/packages/d9/07/73b19acba7237928a8199c5526d9370b842bf51db457c4cbe835d7d2b9cd/imageio_ffmpeg-0.8.2-py3-none-win_amd64.whl"
  Sha256 = "c5d528e1daa9c17c71d7a600c31e1a0983ca739a20dd014159b2b7431b0b1ea7"
}
# The parts of the CUDA toolkit 13.2.2 that the build needs, about 480 MB.
$cuda = @(
  @{ Name = "cuda_nvcc"; Version = "13.2.86"; Sha256 = "3e9b024c9a3199689721b4a02bf7337aaea7bedc5ddd42a08ed34d9c81fe1e3e" }
  @{ Name = "cuda_crt"; Version = "13.2.86"; Sha256 = "a8d61bacb23bbc7131b9ccff0876abec3edb68f3b767bfb0377e5571892e9c19" }
  @{ Name = "cuda_cudart"; Version = "13.2.86"; Sha256 = "024e0c1055343d9d2a7d35c90fb7695db14cc2f05bb962198eb18b92c73b32be" }
  @{ Name = "cuda_cccl"; Version = "13.2.86"; Sha256 = "f8d75fba1f3b597ae625283fe3a03928f09223be75941a69c497e2b412b752be" }
  @{ Name = "cuda_nvtx"; Version = "13.2.86"; Sha256 = "f5c8f8ca6bcc01fa4139da151bbb6de2858fb26df9cd5b370da07d67169a6260" }
  @{ Name = "cuda_profiler_api"; Version = "13.2.86"; Sha256 = "c611ef0c8e8b81d8fd6cc5b728a5c6fc7e9491091273adc0aa9ff4356c2dcb7b" }
  @{ Name = "libnvvm"; Version = "13.2.86"; Sha256 = "293de78978866080e7d8b43d316a27c45a51eda1ffccd1bd01b6b624d5f88779" }
  @{ Name = "libcublas"; Version = "13.4.1.3"; Sha256 = "bc6f590490134f4dbe29672b72e536c44362cc5f738a0f7e48c8c3c141e9b24a" }
)

function Assert-Prerequisites {
  if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo was not found. Install Rust from https://rustup.rs and open a new window."
  }
  $program = Join-Path $programs "whisper-tool.exe"
  if (Get-Process whisper-tool -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $program }) {
    throw "Whisper Screen Tools is running. Choose 'Stop Whisper' in the menu of its tray icon first."
  }
}

# Runs a program and stops the script when it reports an error.
function Invoke-Program([string]$Program, [string[]]$Arguments) {
  & $Program @Arguments
  if ($LASTEXITCODE -ne 0) { throw "$Program $($Arguments -join ' ') ended with code $LASTEXITCODE" }
}

# The generations of the NVIDIA cards in this PC in the words of the compiler, "86-real" for an RTX 30. The compiler of
# CUDA 13 knows none before 7.5.
function Get-CardGenerations {
  if (-not (Get-Command nvidia-smi -ErrorAction SilentlyContinue)) { return }
  $found = & nvidia-smi "--query-gpu=compute_cap" "--format=csv,noheader"
  $found | Where-Object { $_ -match '^\d+\.\d+$' -and [version]$_ -ge [version]"7.5" } |
    Sort-Object -Unique | ForEach-Object { $_.Replace(".", "") + "-real" }
}

# Virus scanners read new files as soon as they are closed. Windows does not rename them until that is over.
function Move-NewItem([string]$Path, [string]$Target) {
  for ($attempt = 1; $true; $attempt++) {
    try {
      Move-Item -LiteralPath $Path -Destination $Target
      return
    } catch {
      if ($attempt -eq 60) { throw }
      Start-Sleep -Seconds 1
    }
  }
}

function Get-Download([string]$Url, [string]$Sha256) {
  $folder = Join-Path $toolchain "downloads"
  $file = Join-Path $folder ([Uri]$Url).Segments[-1]
  if (Test-Path -LiteralPath $file) { return $file }

  Write-Host "  $Url"
  New-Item -ItemType Directory -Path $folder -Force | Out-Null
  Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile "$file.part"
  $found = (Get-FileHash -LiteralPath "$file.part" -Algorithm SHA256).Hash
  if ($found -ne $Sha256) {
    Remove-Item -LiteralPath "$file.part"
    throw "$Url has the wrong SHA-256: $found instead of $Sha256"
  }
  Move-NewItem "$file.part" $file
  return $file
}

# Unpacks what `Place` gives a path for, relative to the folder. `Place` gets the path inside the archive.
function Expand-Selected([string]$Archive, [string]$Folder, [scriptblock]$Place) {
  $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
  try {
    foreach ($entry in $zip.Entries) {
      if ($entry.FullName.EndsWith("/")) { continue }
      $relative = & $Place $entry.FullName
      if (-not $relative) { continue }
      if ($relative -match '(^|[\\/])\.\.([\\/]|$)|:') { throw "$Archive contains the path $($entry.FullName)" }
      $target = Join-Path $Folder $relative
      New-Item -ItemType Directory -Path (Split-Path $target) -Force | Out-Null
      [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $target, $true)
    }
  } finally {
    $zip.Dispose()
  }
}

# Fills a folder completely or not at all, so that a cancelled run leaves nothing half unpacked.
function Initialize-Folder([string]$Folder, [scriptblock]$Fill) {
  if (Test-Path -LiteralPath $Folder) { return }
  $part = "$Folder.part"
  if (Test-Path -LiteralPath $part) { Remove-Item -LiteralPath $part -Recurse -Force }
  & $Fill $part
  Move-NewItem $part $Folder
}

function Get-Libclang {
  Initialize-Folder (Join-Path $toolchain "libclang") {
    param($Folder)
    Expand-Selected (Get-Download $libclang.Url $libclang.Sha256) $Folder {
      param($Path)
      if ($Path -like "*/libclang.dll") { "libclang.dll" }
    }
  }
}

function Get-CudaToolkit {
  Initialize-Folder (Join-Path $toolchain "cuda") {
    param($Folder)
    foreach ($package in $cuda) {
      $name = $package.Name
      $file = "$name-windows-x86_64-$($package.Version)-archive.zip"
      $url = "https://developer.download.nvidia.com/compute/cuda/redist/$name/windows-x86_64/$file"
      Expand-Selected (Get-Download $url $package.Sha256) $Folder {
        param($Path)
        # Every archive has one folder at the top. Without it the parts fit into each other.
        $inner = $Path.Substring($Path.IndexOf("/") + 1)
        if ($inner -eq "LICENSE") { "licenses/$name.txt" } else { $inner }
      }
    }
  }
}

function Copy-Program([string]$Source, [string]$Folder) {
  New-Item -ItemType Directory -Path $Folder -Force | Out-Null
  Copy-Item -LiteralPath $Source -Destination $Folder -Force
}

function Build-Application {
  $packages = @("-p", "whisper-tool", "-p", "tool-annotator")
  Invoke-Program "cargo" (@("build", "--release", "--locked") + $packages + @("--target-dir", $build))
  Copy-Program (Join-Path $build "release\whisper-tool.exe") $programs
  Copy-Program (Join-Path $build "release\whisper-annotator.exe") $programs
  # With this file a crash report names functions and lines.
  Copy-Program (Join-Path $build "release\whisper_tool.pdb") $programs
}

function Build-Engine([string]$Variant) {
  $folder = Join-Path $programs "engine-$Variant"
  Invoke-Program (Join-Path $root "crates\engine\build.cmd") @($Variant, $toolchain)
  Copy-Program (Join-Path $engineBuild "engine-$Variant\release\whisper-engine.exe") $folder
}

function Copy-CudaLibraries {
  $folder = Join-Path $programs "engine-cuda"
  foreach ($library in "cublas64_13.dll", "cublasLt64_13.dll") {
    Copy-Program (Join-Path $toolchain "cuda\bin\x64\$library") $folder
  }
  Copy-Program (Join-Path $toolchain "cuda\licenses\libcublas.txt") $folder
}

# The program would prefer the one of an earlier run.
function Remove-CudaEngine {
  $folder = Join-Path $programs "engine-cuda"
  if (Test-Path -LiteralPath $folder) { Remove-Item -LiteralPath $folder -Recurse -Force }
}

function Get-Ffmpeg {
  Expand-Selected (Get-Download $ffmpeg.Url $ffmpeg.Sha256) $programs {
    param($Path)
    if ($Path -like "*/ffmpeg-*.exe") { "ffmpeg.exe" }
  }
}

Assert-Prerequisites
$cardGenerations = @(if (-not $NoCuda) { Get-CardGenerations })
if (-not $NoCuda -and -not $cardGenerations) {
  Write-Host "No NVIDIA card that CUDA 13 supports (GTX 16, RTX 20 or newer), or no driver for it."
  Write-Host "Recognition will run on the processor."
}

Push-Location $root
try {
  # The first two steps use all compilers. So whatever is missing is known before the large downloads.
  Write-Host "Building the application and the image editor"
  Build-Application
  Get-Ffmpeg

  Write-Host "Building the speech recognition for the processor"
  Get-Libclang
  Build-Engine "cpu"

  if ($cardGenerations) {
    Write-Host "Building the speech recognition for the NVIDIA card, which takes 10 to 40 minutes"
    Get-CudaToolkit
    $env:CMAKE_CUDA_ARCHITECTURES = $cardGenerations -join ";"
    Build-Engine "cuda"
    Copy-CudaLibraries
  } else {
    Remove-CudaEngine
  }
} finally {
  $env:CMAKE_CUDA_ARCHITECTURES = $null
  Pop-Location
}

Write-Host ""
Write-Host "Done. Start it with 'Start WHISPER.cmd'. Shortcuts: install-tray-shortcut.ps1."
