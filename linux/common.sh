# Shared by setup.sh, shaders.sh and play.sh (sourced, not run).
# Everything the scripts make lives in one state folder:
#   VICTORY_LINUX_HOME (default ${XDG_DATA_HOME:-$HOME/.local/share}/victory-linux)
#     bin/          victory.exe (copied from the build) and the fixed wineserver
#     prefix/       the Wine prefix (the title's saves live in it too)
#     shader-cache/ the layer's translated shaders (VICTORY_CACHE_DIR)
#     driver-cache/ the driver's compiled pipelines; vkd3d-cache/ vkd3d-proton's
#     downloads/    vkd3d-proton, DXVK and d3dcompiler_47, checked by SHA-256
#     logs/ captures/

LINUX_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO_DIR=$(dirname "$LINUX_DIR")
STATE=${VICTORY_LINUX_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}/victory-linux}
BIN=$STATE/bin
EXE=$BIN/victory.exe
SERVER=$BIN/wineserver
PFX=$STATE/prefix
CACHE=$STATE/shader-cache
LOGS=$STATE/logs
CAPS=$STATE/captures

die() { echo "error: $*" >&2; exit 1; }
note() { echo "== $*"; }

# A Linux path as the title sees it through the prefix's Z: drive (Z: is /).
win_path() { local p; p=$(realpath -m "$1"); printf 'Z:%s' "${p//\//\\}"; }

# The title folder must hold the title's main executable.
check_title_dir() {
  [ -n "${1:-}" ] || die "give the title folder (the one with game_scarlett_master.exe) as the first argument"
  [ -f "$1/game_scarlett_master.exe" ] || die "no game_scarlett_master.exe in '$1': give the folder of your own copy of the title"
}

# What play.sh and shaders.sh need from setup.sh.
check_setup_done() {
  [ -x "$SERVER" ] || die "no fixed wineserver in $BIN: run linux/setup.sh first"
  [ -f "$EXE" ] || die "no victory.exe in $BIN: run linux/setup.sh first"
  [ -f "$PFX/system.reg" ] || die "no Wine prefix in $PFX: run linux/setup.sh first"
}

# Wine, vkd3d-proton and driver settings of every run in the prefix.
wine_env() {
  export WINEPREFIX="$PFX"
  export WINEDEBUG="${WINEDEBUG:-fixme-all}"
  export WINEDLLOVERRIDES="d3d12,d3d12core,dxgi,d3dcompiler_47=n"
  # Leave this as it is: see "Troubleshooting" in linux/README.md.
  export VKD3D_CONFIG=no_descriptor_heap
  export VKD3D_DEBUG=warn DXVK_LOG_LEVEL=warn DXVK_CONFIG="dxgi.hideNvidiaGpu = False"
  export VKD3D_SHADER_CACHE_PATH="$STATE/vkd3d-cache"
  if [ -n "${VICTORY_LINUX_GPU:-}" ]; then
    export DXVK_FILTER_DEVICE_NAME="$VICTORY_LINUX_GPU" VKD3D_FILTER_DEVICE_NAME="$VICTORY_LINUX_GPU"
  fi
  # The driver's pipeline cache: a folder of its own, big enough that it is never
  # trimmed (the NVIDIA default is 1 GiB, shared with every other program).
  export __GL_SHADER_DISK_CACHE=1 __GL_SHADER_DISK_CACHE_PATH="$STATE/driver-cache"
  export __GL_SHADER_DISK_CACHE_SIZE=$((16 * 1024 * 1024 * 1024))
  export MESA_SHADER_CACHE_DIR="$STATE/driver-cache" MESA_SHADER_CACHE_MAX_SIZE=16G
  mkdir -p "$STATE/driver-cache" "$STATE/vkd3d-cache" "$CACHE" "$LOGS"
  export VICTORY_CACHE_DIR
  VICTORY_CACHE_DIR=$(win_path "$CACHE")
}

# Exports the VAR=value lines of a file (comments and blank lines skipped).
load_env_file() {
  local line
  while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in '' | '#'*) continue ;; esac
    [[ $line =~ ^[A-Za-z_][A-Za-z0-9_]*= ]] || die "$1: not a VAR=value line: $line"
    export "${line?}"
  done < "$1"
}

# Exports VAR=value arguments; anything else stops the script.
export_args() {
  local kv
  for kv in "$@"; do
    [[ $kv =~ ^[A-Za-z_][A-Za-z0-9_]*= ]] || die "not a VAR=value argument: '$kv'"
    export "${kv?}"
  done
}

# The title's shader programs left out (16-hex-digit fingerprints, comma separated).
skip_list() {
  local list
  list=$(grep -v '^#' "$LINUX_DIR/skip-pipelines.txt" | tr -s ' \n' ',' | sed 's/^,//; s/,$//')
  [ "${VICTORY_LINUX_REFLECTIONS:-0}" = 1 ] || list=$list,2cc4c197ee29e291
  printf '%s' "$list"
}

# Wine runs the wineserver next to its own binary and ignores WINESERVER= when
# that one exists, so the fixed server is started first, persistent, on the
# prefix: every Wine process of the prefix then talks to it.
server_start() {
  "$SERVER" -k 2>/dev/null || true
  "$SERVER" -p || die "the fixed wineserver ($SERVER) does not start: run linux/setup.sh again"
}
server_stop() { "$SERVER" -k 2>/dev/null || true; }

# The PID of the wineserver whose binary is ours, if one runs.
server_pid() {
  local p
  for p in $(pgrep -x wineserver || true); do
    [ "$(readlink "/proc/$p/exe" 2>/dev/null)" = "$(realpath "$SERVER")" ] && { echo "$p"; return; }
  done
  return 0
}

# Refuses when the title already runs (from here or anywhere else on this machine).
check_not_running() {
  if pgrep -f '^\./victory\.exe run' >/dev/null; then
    die "the title is already running (Wine shows it as a process named 'main'): close it with its own script first"
  fi
}

# Says so when the driver still has many pipelines to build (a new prefix or driver):
# reads the first "(N being made)" of the run's log. ~5 a second was measured.
pipeline_notice() {
  local n i
  for i in $(seq 60); do
    sleep 2
    n=$(grep -m1 -oE '\([0-9]+ being made\)' "$1" 2>/dev/null | tr -dc '0-9' || true)
    [ -n "$n" ] && break
  done
  if [ "${n:-0}" -gt 100 ]; then
    echo "first run: the driver is building $n pipelines, the picture is black or incomplete for about $(((n + 299) / 300)) minutes; let it run"
  fi
  return 0
}
