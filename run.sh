#!/usr/bin/env bash
# ─────────────────────────────────────────────────────────────────────────────
# whisper_tool launcher / lifecycle manager (Linux · Wayland · Hyprland)
#
#   ./run.sh            start the daemon in the FOREGROUND (Ctrl+C to stop)
#   ./run.sh --bg       start detached, log to run.log, print the PID
#   ./run.sh --config my_config.yaml --bg
#   ./run.sh status     show daemon / socket / paste-injector state
#   ./run.sh stop       cleanly stop a running daemon (SIGINT)
#   ./run.sh restart    stop then start (respects --bg)
#
# Why this exists: on Wayland the daemon has NO global key listener — Hyprland
# binds Super+B/Z/X/C/V/R to `main.py --trigger ...` clients that talk to the
# daemon over a Unix socket. The daemon must be running for any key to work,
# and there is NO single-instance lock in the code: a second daemon silently
# unlinks and steals the socket from the first. This script refuses to
# double-start and manages the lifecycle around that fact.
# ─────────────────────────────────────────────────────────────────────────────
set -euo pipefail

# ── Resolve absolute paths (independent of the caller's cwd) ─────────────────
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VENV_PY="$REPO/venv/bin/python"
APP="$REPO/main.py"
DIST="$REPO/dist/index.html"
LOG="$REPO/run.log"
CONFIG="${WHISPER_TOOL_CONFIG:-$REPO/config.yaml}"

# ── Tiny colour helpers ──────────────────────────────────────────────────────
if [ -t 1 ]; then
  c_g=$'\e[32m'; c_y=$'\e[33m'; c_r=$'\e[31m'; c_c=$'\e[36m'; c_d=$'\e[2m'; c_0=$'\e[0m'
else
  c_g=; c_y=; c_r=; c_c=; c_d=; c_0=
fi
ok()   { printf '  %s✓%s %s\n' "$c_g" "$c_0" "$*"; }
warn() { printf '  %s!%s %s\n' "$c_y" "$c_0" "$*"; }
err()  { printf '  %s✗%s %s\n' "$c_r" "$c_0" "$*" >&2; }
info() { printf '  %s•%s %s\n' "$c_c" "$c_0" "$*"; }

have() { command -v "$1" >/dev/null 2>&1; }

show_help() {
  sed -n '2,18s/^# \{0,1\}//p' "${BASH_SOURCE[0]}"
}

# ── Find THIS repo's daemon PID(s) ──────────────────────────────────────────
# A real daemon is `<python> <repo>/main.py [...]`. We require argv[0] to be a
# python interpreter AND an argv token to be this repo's main.py — so a shell
# wrapper, an editor (`vim main.py`), or a grep that merely *contains* the
# string "main.py" is never mistaken for the daemon. `--trigger` clients
# (short-lived) are excluded explicitly.
find_daemon_pids() {
  local pid base tok cwd matched
  local -a argv
  for pid in $(pgrep -f 'main\.py' 2>/dev/null || true); do
    [ "$pid" = "$$" ] && continue
    [ -r "/proc/$pid/cmdline" ] || continue
    argv=()
    mapfile -d '' -t argv < "/proc/$pid/cmdline" 2>/dev/null || continue
    [ "${#argv[@]}" -ge 2 ] || continue
    base="${argv[0]##*/}"
    case "$base" in python*) : ;; *) continue ;; esac   # argv[0] must be python
    matched=0
    for tok in "${argv[@]}"; do
      [ "$tok" = "--trigger" ] && { matched=0; break; }   # trigger client → skip
      [ "$tok" = "$APP" ] && matched=1
      if [ "${tok##*/}" = "main.py" ]; then
        cwd="$(readlink "/proc/$pid/cwd" 2>/dev/null || true)"
        [ "$cwd" = "$REPO" ] && matched=1
      fi
    done
    [ "$matched" = "1" ] && printf '%s\n' "$pid"
  done
}

# ── Is a daemon actually serving the socket? (liveness, not just a PID) ──────
# A live daemon replies "ERR unknown <name>" to an unknown trigger; an absent
# socket makes the client print "...not found". Distinguish on the text.
daemon_alive() {
  local out
  out="$("$VENV_PY" "$APP" --trigger __runsh_probe__ tap 2>&1 || true)"
  [[ "$out" == *"ERR unknown"* ]]
}

socket_path() {
  if [ -n "${WHISPER_TOOL_SOCKET:-}" ]; then
    printf '%s\n' "$WHISPER_TOOL_SOCKET"
  else
    printf '%s\n' "${XDG_RUNTIME_DIR:-/tmp}/whisper-tool.$(id -u).sock"
  fi
}

# ── Preflight: deps that MUST be present, plus a soft capability report ──────
preflight() {
  local hard_fail=0

  # Hard requirements ---------------------------------------------------------
  if [ ! -x "$VENV_PY" ]; then
    err "venv interpreter missing: $VENV_PY"
    err "Run ./install.sh first."
    return 1
  fi
  ok "venv python: $("$VENV_PY" --version 2>&1)"

  # Cheap import sanity check — catches a half-installed venv before we boot a
  # daemon that would crash mid-startup.
  if ! "$VENV_PY" -c 'import app.platform as p' >/dev/null 2>&1; then
    err "venv cannot import the app — dependencies look incomplete."
    err "Run ./install.sh (or: $VENV_PY -m pip install -r requirements.txt)."
    return 1
  fi
  ok "Python deps import cleanly"

  # Wayland sanity (non-fatal) ------------------------------------------------
  if [ "${XDG_SESSION_TYPE:-}" = "wayland" ]; then
    ok "Wayland session (${XDG_CURRENT_DESKTOP:-?})"
  else
    warn "Not a Wayland session — Hyprland triggers won't fire global hotkeys."
  fi

  # Electron annotator bundle (build on demand, non-fatal) --------------------
  if [ -f "$DIST" ]; then
    ok "Annotator bundle present (dist/index.html)"
  else
    warn "Annotator bundle missing — building it (npm run build:annotator)…"
    if have npm && (cd "$REPO" && npm run build:annotator >/dev/null 2>&1); then
      ok "Annotator bundle built"
    else
      warn "Build failed/skipped — Super+C falls back to the Tk annotator (also needs tkinter)."
    fi
  fi

  # Paste injector (voice → focused window) -----------------------------------
  if have wtype; then
    ok "Paste injector: wtype (auto-paste of dictated text works)"
  elif have ydotool; then
    if pgrep -x ydotoold >/dev/null 2>&1; then
      ok "Paste injector: ydotool (ydotoold already running)"
    elif [ -w /dev/uinput ]; then
      info "Starting ydotoold (background)…"
      (ydotoold >/dev/null 2>&1 &) && ok "ydotoold started"
    else
      warn "ydotool present but ydotoold not running and /dev/uinput not writable."
      warn "  sudo modprobe uinput && sudo chown \$USER /dev/uinput && ydotoold &"
      warn "  → dictated text still lands on the clipboard (paste with Ctrl+V)."
    fi
  else
    warn "No wtype/ydotool — dictated text goes to the clipboard only (paste with Ctrl+V)."
  fi

  # Soft capability report ----------------------------------------------------
  have wl-copy   && ok   "Clipboard: wl-copy"                || warn "wl-copy missing (clipboard falls back to xclip/xsel/pyperclip)"
  have grim      && ok   "Screenshot fallback: grim"         || warn "grim missing (only mss screen-grab path available)"
  have slurp     && ok   "Region picker: slurp"              || warn "slurp missing (region select needs tkinter instead)"
  have ffmpeg    && ok   "Video export: ffmpeg"              || warn "ffmpeg missing (MP4 export degrades; GIF + frames still work)"
  have notify-send && ok "Notifications: notify-send"        || warn "notify-send missing (notifications need tkinter instead)"
  have hyprctl   && ok   "Focus-lock / terminal-paste: hyprctl" || warn "hyprctl missing (focus-lock + smart paste degrade)"

  return $hard_fail
}

cmd_status() {
  printf '%s── whisper_tool status ──%s\n' "$c_c" "$c_0"
  local pids; pids="$(find_daemon_pids | tr '\n' ' ' | sed 's/ *$//')"
  if [ -n "$pids" ]; then
    ok "Daemon RUNNING (pid: $pids)"
  else
    warn "Daemon NOT running"
  fi
  local sp; sp="$(socket_path)"
  if daemon_alive; then
    ok "Socket live: $sp (daemon answers triggers)"
  elif [ -S "$sp" ]; then
    warn "Socket file present but STALE (no daemon answering): $sp"
  else
    warn "Socket absent: $sp"
  fi
  if have wtype; then ok "Paste injector: wtype"
  elif have ydotool && pgrep -x ydotoold >/dev/null 2>&1; then ok "Paste injector: ydotool (ydotoold up)"
  else warn "Paste injector: none active (clipboard-only)"; fi
}

cmd_stop() {
  local pids pid; pids="$(find_daemon_pids)"
  if [ -z "$pids" ]; then warn "No running daemon to stop."; return 0; fi
  info "Stopping daemon (SIGINT): $(echo "$pids" | tr '\n' ' ')"
  # SIGINT == Ctrl+C: triggers the clean shutdown path (restores focus lock,
  # unlinks the socket) rather than leaving the system in a weird state.
  # A per-pid loop (not a kill pipeline) so a pid that died in the race
  # doesn't abort the script under `set -e`.
  for pid in $pids; do kill -INT "$pid" 2>/dev/null || true; done
  # Clean shutdown joins worker threads + restores focus lock — give it time.
  for _ in $(seq 1 100); do
    [ -z "$(find_daemon_pids)" ] && { ok "Daemon stopped."; return 0; }
    sleep 0.1
  done
  warn "Still alive after 10s — sending SIGTERM."
  for pid in $(find_daemon_pids); do kill -TERM "$pid" 2>/dev/null || true; done
  sleep 0.5
  [ -z "$(find_daemon_pids)" ] && ok "Daemon stopped." || warn "Daemon may still be running."
}

cmd_start() {
  local background="$1"

  if [ -n "$(find_daemon_pids)" ] || daemon_alive; then
    warn "A whisper_tool daemon is already running — refusing to double-start."
    warn "(A second daemon would silently steal the IPC socket.)"
    info "Use './run.sh restart' to replace it, or './run.sh status'."
    return 0
  fi

  preflight || return 1

  printf '%s── starting whisper_tool ──%s\n' "$c_c" "$c_0"
  info "Config: $CONFIG"
  info "Socket: $(socket_path)"
  info "First run downloads the Whisper model (~1–3 GB) and warms the mic (≤5s)."

  if [ "$background" = "1" ]; then
    # Detached: survives this shell, logs to run.log.
    nohup "$VENV_PY" "$APP" --config "$CONFIG" >>"$LOG" 2>&1 &
    local pid=$!
    disown "$pid" 2>/dev/null || true
    # Wait (bounded) for the socket to appear so we report real readiness.
    local sp; sp="$(socket_path)"
    for _ in $(seq 1 600); do
      [ -S "$sp" ] && break
      kill -0 "$pid" 2>/dev/null || { err "Daemon exited early — see $LOG"; tail -n 15 "$LOG" >&2 || true; return 1; }
      sleep 0.1
    done
    if [ -S "$sp" ]; then
      ok "Daemon ready (pid $pid). Logs → $LOG"
    else
      warn "Daemon pid $pid started but socket not up yet — check $LOG"
    fi
  else
    # Foreground: Ctrl+C stops it cleanly. exec hands the terminal to Python.
    info "Running in foreground — press Ctrl+C to stop."
    exec "$VENV_PY" "$APP" --config "$CONFIG"
  fi
}

# ── Arg parsing ──────────────────────────────────────────────────────────────
BG=0; ACTION="start"
while (($#)); do
  case "$1" in
    --bg|-b)
      BG=1; shift ;;
    --config|-c)
      if [ $# -lt 2 ]; then
        err "--config requires a path"
        ACTION="help"
        break
      fi
      CONFIG="$2"; shift 2 ;;
    start)
      ACTION="start"; shift ;;
    stop)
      ACTION="stop"; shift ;;
    restart)
      ACTION="restart"; shift ;;
    status|-s)
      ACTION="status"; shift ;;
    -h|--help)
      ACTION="help"; shift ;;
    *)
      err "Unknown argument: $1"
      ACTION="help"
      break ;;
  esac
done

case "$ACTION" in
  start)   cmd_start "$BG" ;;
  stop)    cmd_stop ;;
  restart) cmd_stop; cmd_start "$BG" ;;
  status)  cmd_status ;;
  help)    show_help ;;
esac
