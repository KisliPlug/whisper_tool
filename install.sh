#!/usr/bin/env bash
# Arch Linux installer for Whisper Screen Tools.
#
# Idempotent — re-running upgrades pip/npm deps in place and skips
# already-installed pacman packages. Does NOT touch your Hyprland
# config or set up ydotoold; those are pointed out at the end so you
# can decide how strict you want the permissions setup to be.
#
# Usage:
#   ./install.sh            # full install
#   ./install.sh --no-cuda  # skip the NVIDIA wheels
#   ./install.sh --venv PATH  # use a custom venv path (default: ./venv)
set -euo pipefail

VENV=venv
WITH_CUDA=1

while (( $# )); do
    case "$1" in
        --no-cuda)
            WITH_CUDA=0
            shift
            ;;
        --venv)
            VENV=$2
            shift 2
            ;;
        -h|--help)
            sed -n '2,12p' "$0"
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 2
            ;;
    esac
done

bold()  { printf '\033[1m%s\033[0m\n' "$*"; }
green() { printf '\033[32m%s\033[0m\n' "$*"; }
red()   { printf '\033[31m%s\033[0m\n' "$*" >&2; }
yellow(){ printf '\033[33m%s\033[0m\n' "$*"; }

if ! command -v pacman >/dev/null; then
    red "pacman not found — this installer targets Arch Linux only."
    red "On other distros, follow the Linux Installation section in README.md."
    exit 1
fi

if ! command -v python3 >/dev/null; then
    red "python3 not found — install it first (\`sudo pacman -S python\`)."
    exit 1
fi

REPO_ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
cd "$REPO_ROOT"

# Always-needed system packages. tk is optional but small; we install
# it so the Tk fallback annotator and Tk overlays work out of the box.
SYS_PKGS=(
    wl-clipboard
    grim
    slurp
    ydotool
    libnotify
    ffmpeg
    portaudio
    tk
    nodejs
    npm
)

bold "▶ Checking system packages"
MISSING=()
for pkg in "${SYS_PKGS[@]}"; do
    if pacman -Q "$pkg" >/dev/null 2>&1; then
        printf '  ✓ %s\n' "$pkg"
    else
        MISSING+=("$pkg")
        printf '  · %s (missing)\n' "$pkg"
    fi
done

if (( ${#MISSING[@]} )); then
    bold "▶ Installing missing packages with sudo pacman"
    sudo pacman -S --needed --noconfirm "${MISSING[@]}"
fi

bold "▶ Creating Python virtual environment ($VENV)"
if [[ ! -d $VENV ]]; then
    python3 -m venv "$VENV"
fi
# shellcheck disable=SC1090
source "$VENV/bin/activate"

bold "▶ Upgrading pip / wheel"
pip install --upgrade pip wheel >/dev/null

bold "▶ Installing Python dependencies"
pip install -r requirements.txt

if (( WITH_CUDA )); then
    bold "▶ Installing optional NVIDIA CUDA wheels"
    if ! pip install nvidia-cublas-cu12 nvidia-cudnn-cu12; then
        yellow "  CUDA wheels failed (likely no NVIDIA GPU on this host)."
        yellow "  Continuing — CPU inference will still work."
    fi
else
    yellow "▶ Skipping CUDA wheels (--no-cuda)"
fi

bold "▶ Installing npm dependencies"
npm install --no-audit --no-fund

bold "▶ Building the Electron annotator bundle"
npm run build:annotator

bold "▶ Quick import smoke test"
python -c "
from app import platform
print('  backend       :', platform.PLATFORM_NAME)
print('  clipboard ok  :', bool(platform.clipboard_copy.__name__))
print('  hotkey factory:', platform.make_hotkey_manager.__name__)
"

green ""
green "✔ Installation complete."
echo
bold "Next steps (manual — not done by this script):"
cat <<'EOF'

  1) Start ydotool for paste-into-active-window keystrokes:

       sudo modprobe uinput
       sudo chown $USER /dev/uinput
       ydotoold &

     For a permanent setup, write a udev rule (e.g.
     /etc/udev/rules.d/60-uinput.rules) and a systemd user service for
     ydotoold — see the ydotool README.

  2) Add Hyprland binds. Paste the snippet from README.md
     ("Linux hotkeys via Hyprland") into ~/.config/hypr/hyprland.conf,
     replacing the placeholder path with this repo's checkout.

  3) Run the daemon:

       ./run.sh --bg
       ./run.sh status

     Use ./run.sh stop to stop it, or ./run.sh restart --bg after config
     changes.

EOF
