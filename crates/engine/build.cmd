@echo off
rem Builds the recognition program for this computer.
rem
rem   build.cmd cpu|cuda <toolchain folder>
rem
rem The toolchain folder contains
rem   libclang\libclang.dll    reads the declarations of whisper.cpp
rem   cuda\                    the CUDA toolkit, needed for "cuda" only
rem
rem The result is <repository>\target\engine-<cpu|cuda>\release\whisper-engine.exe. ENGINE_TARGET replaces
rem <repository>\target. The files below it have up to 170 characters in their paths, and the compilers stop
rem at 260.
rem
rem CMAKE_CUDA_ARCHITECTURES can name the generations of graphics cards to build for, such as 86-real. Without it
rem all cards of this computer count, and the build fails when CUDA does not support one of them.
setlocal

if "%~2"=="" goto usage
if /i not "%~1"=="cpu" if /i not "%~1"=="cuda" goto usage
for %%F in ("%~dp0..\..") do set "REPOSITORY=%%~fF"
set "TOOLCHAIN=%~f2"

set "MISSING=Rust. It is installed with https://rustup.rs"
where cargo.exe >nul 2>nul || goto missing

set "MISSING=Visual Studio 2022 or newer, or its Build Tools, with the workload Desktop development with C++"
set "PATH=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer;%PATH%"
set "STUDIO="
set "SEARCH=-latest -products * -version 17.0 -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64"
for /f "delims=" %%F in ('vswhere.exe %SEARCH% -property installationPath 2^>nul') do set "STUDIO=%%F"
if not defined STUDIO goto missing
call "%STUDIO%\VC\Auxiliary\Build\vcvars64.bat" >nul || goto missing

set "MISSING=the component C++ CMake tools for Windows of Visual Studio"
set "BUILD_TOOLS=%STUDIO%\Common7\IDE\CommonExtensions\Microsoft\CMake"
if not exist "%BUILD_TOOLS%\CMake\bin\cmake.exe" goto missing
if not exist "%BUILD_TOOLS%\Ninja\ninja.exe" goto missing
set "PATH=%BUILD_TOOLS%\CMake\bin;%BUILD_TOOLS%\Ninja;%PATH%"
rem Projects for Visual Studio would be built without optimization, and CUDA would have to be installed there.
set "CMAKE_GENERATOR=Ninja"
rem A ccache that happens to be installed would leave its files in the user profile.
set "GGML_CCACHE=OFF"

set "LIBCLANG_PATH=%TOOLCHAIN%\libclang"
set "MISSING=%LIBCLANG_PATH%\libclang.dll"
if not exist "%LIBCLANG_PATH%\libclang.dll" goto missing

set "FEATURES="
if /i "%~1"=="cpu" goto build
set "FEATURES=--features cuda"
set "CUDA_PATH=%TOOLCHAIN%\cuda"
set "CUDACXX=%CUDA_PATH%\bin\nvcc.exe"
set "MISSING=the CUDA toolkit in %CUDA_PATH%"
if not exist "%CUDACXX%" goto missing
if not exist "%CUDA_PATH%\nvvm\bin\cicc.exe" goto missing
if not exist "%CUDA_PATH%\lib\x64\cublas.lib" goto missing
rem The sources are UTF-8, which nvcc does not tell the compiler of Visual Studio.
set "CMAKE_CUDA_FLAGS=-Xcompiler=/utf-8"

:build
if not defined ENGINE_TARGET set "ENGINE_TARGET=%REPOSITORY%\target"
set "CARGO_TARGET_DIR=%ENGINE_TARGET%\engine-%~1"
set "MANIFEST=%REPOSITORY%\Cargo.toml"
call :discard_outdated_build || exit /b 1
cargo build --release --locked -p tool-engine --manifest-path "%MANIFEST%" %FEATURES%
set "RESULT=%ERRORLEVEL%"
rem whisper-rs-sys goes on with declarations for Linux when it cannot read the right ones. The name of the file with its
rem messages and the folders above it depend on the version of Cargo.
set "BUILT=%CARGO_TARGET_DIR%\release\build"
findstr /s /c:"Unable to generate bindings" "%BUILT%\output" "%BUILT%\stdout" 2>nul && goto wrong_declarations
exit /b %RESULT%

:wrong_declarations
rem Cargo would not try again by itself.
call :discard_build
>&2 echo %~nx0: libclang could not read the declarations of whisper.cpp, see the line above.
exit /b 1

rem Cargo goes on with what CMake has remembered, even when Visual Studio has been updated since, or when the program is
rem for another card or built with another toolchain now. It also goes on with sources of whisper.cpp of which only a
rem part has been copied.
:discard_outdated_build
if not exist "%CARGO_TARGET_DIR%" mkdir "%CARGO_TARGET_DIR%"
set "BASIS_FILE=%CARGO_TARGET_DIR%\basis.txt"
for /d /r "%CARGO_TARGET_DIR%\release\build" %%F in (whisper.cp?) do (
  if not exist "%%F\..\build\CMakeCache.txt" del "%BASIS_FILE%" 2>nul
)
set "BASIS=[%CMAKE_CUDA_ARCHITECTURES%] %TOOLCHAIN% %VCToolsInstallDir%%WindowsSDKVersion%"
rem The other form of variables lets a path contain any character. The code page may not have all of them, so only the
rem files can be compared.
>"%BASIS_FILE%.new" cmd.exe /d /v:on /c "echo !BASIS!"|| exit /b 1
fc.exe /b "%BASIS_FILE%" "%BASIS_FILE%.new" >nul 2>nul && exit /b 0
if exist "%CARGO_TARGET_DIR%\release\build" call :discard_build || exit /b 1
move /y "%BASIS_FILE%.new" "%BASIS_FILE%" >nul
exit /b

:discard_build
cargo clean --release -p whisper-rs-sys --manifest-path "%MANIFEST%"
exit /b

:missing
setlocal EnableDelayedExpansion
>&2 echo %~nx0: this is missing: !MISSING!
exit /b 1

:usage
>&2 echo Usage: %~nx0 cpu^|cuda ^<toolchain folder^>
exit /b 1
