#!/usr/bin/env bash
# Builds and installs Whisper Screen Tools on Arch Linux. Run it again after every update.
#
#   ./install.sh             with NVIDIA support if there is a card for it
#   ./install.sh --no-cuda   recognition on the processor only
#
# It changes neither the Hyprland configuration nor the permissions for ydotool. What is left to do
# by hand is printed at the end.
set -euo pipefail
shopt -s globstar

with_cuda=1
while (($#)); do
  case "$1" in
    --no-cuda) with_cuda=0 ;;
    -h | --help)
      sed -n '2,/^# by hand/s/^# \{0,1\}//p' "$0"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
  esac
  shift
done

bold() { printf '\033[1m%s\033[0m\n' "$*"; }
red()  { printf '\033[31m%s\033[0m\n' "$*" >&2; }

cd -- "$(dirname -- "${BASH_SOURCE[0]}")"

if ! command -v pacman >/dev/null; then
  red "pacman not found. This script is for Arch Linux."
  red "For other distributions see 'Installation (Linux)' in README.md."
  exit 1
fi

# The generations of the NVIDIA cards in this PC in the words of the compiler, "86-real" for an RTX 30. The compiler of
# CUDA 13 knows none before 7.5.
card_generations() {
  nvidia-smi --query-gpu=compute_cap --format=csv,noheader 2>/dev/null |
    awk -F. '/^[0-9]+\.[0-9]+$/ && $1 * 10 + $2 >= 75 { print $1 $2 "-real" }' | sort -u | paste -sd ';'
}

if ((with_cuda)); then
  generations="$(card_generations || true)"
  if [ -z "$generations" ]; then
    bold "No NVIDIA card that CUDA 13 supports (GTX 16, RTX 20 or newer), or no driver for it."
    bold "Recognition will run on the processor."
    with_cuda=0
  fi
fi

install_packages() {
  local packages=(
    base-devel cmake ninja clang portaudio     # build
    wl-clipboard grim slurp wtype              # Wayland: clipboard, screenshots, paste
    xclip ydotool                              # X11: clipboard, paste
    libnotify libpulse                         # popups, beeps
    libglvnd libxkbcommon                      # image editor
  )
  # rustup and the rust package exclude each other.
  command -v cargo >/dev/null || packages+=(rust)
  ((with_cuda)) && packages+=(cuda)

  local missing=() name
  for name in "${packages[@]}"; do
    pacman -Q "$name" >/dev/null 2>&1 || missing+=("$name")
  done
  if ((${#missing[@]})); then
    bold "Installing ${missing[*]}"
    sudo pacman -S --needed --noconfirm "${missing[@]}"
  fi
}

# Package `cuda` names a compiler that it can work with. This shell may be older than the package, a new login shell
# knows the name. Whatever else a login prints stands before the last line.
choose_compiler_for_cuda() {
  local compiler
  compiler="${NVCC_CCBIN:-$(bash -lc 'printf "\n%s\n" "${NVCC_CCBIN:-}"' | tail -n 1)}"
  [ -z "$compiler" ] || export NVCC_CCBIN="$compiler"
}

# Cargo goes on with what it has built, even when the compilers have been updated since, or when the program is for
# another card now. It also goes on with sources of whisper.cpp of which only a part has been copied.
discard_outdated_build() {
  local folder="$1" basis="$2" sources
  # The names of the folders in between depend on the version of Cargo.
  for sources in "$folder"/release/build/**/whisper.cpp; do
    if [ -d "$sources" ] && [ ! -f "$sources/../build/CMakeCache.txt" ]; then
      rm -f "$folder/basis.txt"
    fi
  done
  if [ "$(cat "$folder/basis.txt" 2>/dev/null)" = "$basis" ]; then
    return
  fi
  if [ -d "$folder/release/build" ]; then
    # With --target-dir newer versions of Cargo clean only what they have created, and this script has made the folder.
    CARGO_TARGET_DIR="$folder" cargo clean --release -p whisper-rs-sys
  fi
  mkdir -p "$folder"
  printf '%s\n' "$basis" >"$folder/basis.txt"
}

build_engine() {
  local variant="$1" basis="$2"
  shift 2
  bold "Building the speech recognition ($variant)"
  discard_outdated_build "target/engine-$variant" "$basis"
  cargo build --release --locked -p tool-engine --target-dir "target/engine-$variant" "$@"
  install -Dm755 "target/engine-$variant/release/whisper-engine" "bin/engine-$variant/whisper-engine"
}

install_packages

bold "Building the application and the image editor"
cargo build --release --locked -p whisper-tool -p tool-annotator --target-dir target
install -Dm755 -t bin target/release/whisper-tool target/release/whisper-annotator

compiler="$(c++ -dumpfullversion)"
build_engine cpu "$compiler"
if ((with_cuda)); then
  export CUDA_PATH="${CUDA_PATH:-/opt/cuda}"
  export PATH="$CUDA_PATH/bin:$PATH"
  export CMAKE_CUDA_ARCHITECTURES="$generations"
  choose_compiler_for_cuda
  build_engine cuda "$generations, $compiler, ${NVCC_CCBIN:-}, $(nvcc --version | tail -n 1)" --features cuda
else
  # The program would prefer the one of an earlier run.
  rm -rf bin/engine-cuda
fi

bold "Done. Left to do by hand:"
cat <<'EOF_STEPS'

  1) Under Wayland wl-copy copies dictated text and wtype pastes it. Both are ready. Under X11 xclip
     and ydotool do the same, and ydotool needs its service:

       sudo modprobe uinput
       sudo chown $USER /dev/uinput
       ydotoold &

     For a permanent setup write a udev rule and a systemd user service, see the documentation of ydotool.

  2) Add the hotkeys to Hyprland: README.md, "Linux hotkeys via Hyprland".

  3) Start it:

       ./run.sh --bg
       ./run.sh status

EOF_STEPS
