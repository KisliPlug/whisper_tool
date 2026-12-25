#!/usr/bin/env bash
# Starts and stops Whisper Screen Tools on Linux.
#
#   ./run.sh                       run in the foreground, Ctrl+C stops it
#   ./run.sh --bg                  run in the background, output goes to run.log
#   ./run.sh --config FILE --bg    use another configuration
#   ./run.sh status                what is running, and whether text can be pasted
#   ./run.sh stop                  stop it
#   ./run.sh restart --bg          stop it and start it again
#
# Wayland has no global key listener. Hyprland starts `bin/whisper-tool --trigger NAME ACTION` for
# each hotkey, and that client talks to the running program over a Unix socket.
set -euo pipefail

# The system shows the paths of programs without links.
repository="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
repository_as_called="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
program="$repository/bin/whisper-tool"
log="$repository/run.log"
config="${WHISPER_TOOL_CONFIG:-$repository/config.yaml}"

if [ -t 1 ]; then
  green=$'\e[32m'; yellow=$'\e[33m'; red=$'\e[31m'; cyan=$'\e[36m'; plain=$'\e[0m'
else
  green=; yellow=; red=; cyan=; plain=
fi
ok()   { printf '  %s✓%s %s\n' "$green" "$plain" "$*"; }
warn() { printf '  %s!%s %s\n' "$yellow" "$plain" "$*"; }
info() { printf '  %s•%s %s\n' "$cyan" "$plain" "$*"; }
fail() { printf '  %s✗%s %s\n' "$red" "$plain" "$*" >&2; }

have() { command -v "$1" >/dev/null 2>&1; }

# The program looks at the same variable. The tools for Wayland do not work under X11.
is_wayland() { [ -n "${WAYLAND_DISPLAY:-}" ]; }

show_help() { sed -n '2,/^#   .*restart/s/^# \{0,1\}//p' "${BASH_SOURCE[0]}"; }

# Process numbers of the running program of this folder, also of the Python program before version 1.0.
running() {
  local pid arguments
  for pid in $(pgrep -x whisper-tool || true) $(pgrep -f 'main\.py' || true); do
    # A process that has just ended has no arguments.
    { mapfile -d '' -t arguments <"/proc/$pid/cmdline"; } 2>/dev/null || continue
    if is_this_program "$pid" || is_former_program "$pid" "${arguments[@]}"; then
      is_trigger_client "${arguments[@]}" || printf '%s\n' "$pid"
    fi
  done
}

is_this_program() {
  case "$(readlink "/proc/$1/exe" 2>/dev/null)" in
    "$program" | "$program (deleted)") return 0 ;;
    *) return 1 ;;
  esac
}

# `python main.py` in this folder, or with the whole path from anywhere.
is_former_program() {
  local pid="$1" interpreter="${2:-}" argument
  [[ "${interpreter##*/}" == python* ]] || return 1
  for argument in "${@:3}"; do
    case "$argument" in
      "$repository/main.py" | "$repository_as_called/main.py") return 0 ;;
      main.py | */main.py) [ "$(readlink "/proc/$pid/cwd" 2>/dev/null)" != "$repository" ] || return 0 ;;
    esac
  done
  return 1
}

# Hyprland starts one for every key.
is_trigger_client() {
  local argument
  for argument; do
    [ "$argument" != --trigger ] || return 0
  done
  return 1
}

# A live program answers an unknown trigger with an error, a leftover socket file does not answer at all.
answers() {
  [[ "$("$program" --trigger __run_sh_probe__ tap 2>&1 || true)" == *"ERR unknown"* ]]
}

socket_path() {
  printf '%s\n' "${WHISPER_TOOL_SOCKET:-${XDG_RUNTIME_DIR:-/tmp}/whisper-tool.$(id -u).sock}"
}

# The Hyprland session in which a process was started.
session_of() {
  # A process that has just ended has no variables.
  { tr '\0' '\n' <"/proc/$1/environ" | sed -n 's/^HYPRLAND_INSTANCE_SIGNATURE=//p'; } 2>/dev/null || true
}

# The program outlives a logout. After the next login it still asks the compositor that is gone.
check_session() {
  local pid session
  [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ] || return 0
  for pid; do
    session="$(session_of "$pid")"
    if [ -n "$session" ] && [ "$session" != "$HYPRLAND_INSTANCE_SIGNATURE" ]; then
      warn "It belongs to an earlier Hyprland session. './run.sh restart --bg' connects it to this one."
    fi
  done
}

check_clipboard() {
  if is_wayland; then
    check_tool wl-copy "Clipboard" "xclip or xsel is used if installed"
  elif have xclip; then
    ok "Clipboard: xclip"
  elif have xsel; then
    ok "Clipboard: xsel"
  else
    warn "Clipboard: neither xclip nor xsel, dictated text cannot be copied without them"
  fi
}

# Fails when only the service of ydotool is missing.
check_paste_tool() {
  if is_wayland && have wtype; then
    ok "Paste: wtype"
  elif have ydotool; then
    pgrep -x ydotoold >/dev/null || return 1
    ok "Paste: ydotool"
  elif is_wayland; then
    warn "Paste: neither wtype nor ydotool, dictated text only goes to the clipboard"
  else
    warn "Paste: ydotool is missing, dictated text only goes to the clipboard"
  fi
}

start_paste_service() {
  if [ -w /dev/uinput ]; then
    (ydotoold >/dev/null 2>&1 &)
    ok "Paste: ydotool, its service has been started"
  else
    warn "Paste: ydotoold is not running and /dev/uinput is not writable, see README.md"
  fi
}

check_editor() {
  if [ -x "$repository/bin/whisper-annotator" ]; then return; fi
  warn "The image editor is missing. ./install.sh builds it."
}

check_tool() {
  if have "$1"; then ok "$2: $1"; else warn "$1 is missing: $3"; fi
}

preflight() {
  if [ ! -x "$program" ]; then
    fail "$program is missing. Run ./install.sh first."
    return 1
  fi
  if is_wayland; then
    ok "Wayland session (${XDG_CURRENT_DESKTOP:-unknown desktop})"
  else
    warn "Not a Wayland session. Screenshots and hotkeys are made for Hyprland."
  fi
  check_editor
  check_paste_tool || start_paste_service
  check_clipboard
  check_tool grim "Screenshots" "no screenshots"
  check_tool slurp "Region picker" "no screenshots"
  check_tool notify-send "Notifications" "no notifications"
  check_tool hyprctl "Focus lock" "no focus lock, no paste into terminals"
}

status() {
  local pids
  mapfile -t pids < <(running)
  if ((${#pids[@]})); then ok "Running, process ${pids[*]}"; else warn "Not running"; fi
  check_session "${pids[@]}"
  if answers; then
    ok "Answers on $(socket_path)"
  elif [ -S "$(socket_path)" ]; then
    warn "Nobody answers on $(socket_path). The file is left over, or the program hangs."
  elif ((${#pids[@]})); then
    warn "No socket yet: the speech model is still loading, and the hotkeys do not work."
  else
    info "No socket: $(socket_path)"
  fi
  check_clipboard
  check_paste_tool || warn "Paste: ydotoold, the service of ydotool, is not running"
}

is_alive() {
  local pid
  for pid; do
    if kill -0 "$pid" 2>/dev/null; then return 0; fi
  done
  return 1
}

# Sends a signal and waits until the processes are gone. They count until they have closed their files, and
# with them the socket.
end() {
  local signal="$1" limit=$((SECONDS + $2))
  shift 2
  # Some of them may have ended by themselves.
  kill "-$signal" "$@" 2>/dev/null || true
  while is_alive "$@"; do
    ((SECONDS < limit)) || return 1
    sleep 0.1
  done
}

stop() {
  local pids
  mapfile -t pids < <(running)
  if ((${#pids[@]} == 0)); then
    warn "Not running."
    return 0
  fi
  info "Stopping"
  if end INT 12 "${pids[@]}"; then
    ok "Stopped."
    return 0
  fi
  warn "Still running after 12 s, ending it."
  if end TERM 2 "${pids[@]}" || end KILL 2 "${pids[@]}"; then
    ok "Ended."
  else
    fail "It does not end, process ${pids[*]}"
    return 1
  fi
}

start_in_background() {
  # In a session of its own, so that Ctrl+C only ends the waiting.
  setsid "$program" --config "$config" >>"$log" 2>&1 </dev/null &
  local pid=$!
  # The first start downloads the model, so there is no fixed limit: wait as long as the program lives.
  info "Loading. The first start downloads the speech model (up to 3 GB)."
  while is_alive "$pid" && ! answers; do sleep 0.5; done
  if is_alive "$pid"; then
    ok "Ready, process $pid. Output: $log"
  else
    fail "It has ended. Last lines of $log:"
    tail -n 15 "$log" >&2
    return 1
  fi
}

start() {
  local pids
  mapfile -t pids < <(running)
  if ((${#pids[@]})); then
    warn "Already running. Use './run.sh restart' to start it again."
    check_session "${pids[@]}"
    return 0
  fi
  if answers; then
    warn "A copy from another folder is already running. Stop it there first."
    return 0
  fi
  preflight
  info "Configuration: $config"
  if [ "$background" = 1 ]; then
    start_in_background
  else
    exec "$program" --config "$config"
  fi
}

refuse() {
  fail "$1"
  show_help >&2
  exit 2
}

action=start
background=0
while (($#)); do
  case "$1" in
    --bg | -b) background=1 ;;
    --config | -c)
      [ $# -ge 2 ] || refuse "$1 needs a file"
      config="$2"
      shift
      ;;
    start | stop | restart | status) action="$1" ;;
    -s) action=status ;;
    -h | --help) action=show_help ;;
    *) refuse "Unknown argument: $1" ;;
  esac
  shift
done

if [ "$action" = restart ]; then
  stop
  action=start
fi
"$action"
