#!/usr/bin/env bash
# usage: linux/play.sh <title folder> [minutes | <n>s] [VAR=value ...]
# Runs the title to play (120 minutes unless given, "300s" for seconds; then it is closed). A
# VAR=value given here wins over linux/recipe.env.txt. Script settings:
#   VICTORY_LINUX_GPU=<name part>   only the card whose name holds this (e.g. "RTX 4070")
#   VICTORY_LINUX_MEM_MAX=18G       cap the title's memory with systemd-run (8G of swap more)
#   VICTORY_LINUX_ENTERS=0          do not press Enter for the first screens
#   VICTORY_LINUX_REFLECTIONS=1     run the reflections' tile pass (purple eyes without ray tracing)
#   VICTORY_LINUX_XID_GUARD=0       do not close the title at the card's first Xid error
#   VICTORY_LINUX_CONSOLE=series-x  the Series X profile (does not fit in 32 GiB here)
# Close the title with Ctrl+C here or by its own menu; never start a second run.
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"

title=${1:-}
check_title_dir "$title"
shift
secs=7200
if [[ ${1:-} =~ ^[0-9]+s$ ]]; then secs=$((10#${1%s})); shift
elif [[ ${1:-} =~ ^[0-9]+$ ]]; then secs=$((10#$1 * 60)); shift
fi
check_setup_done
mkdir -p "$LOGS"

# One run at a time: the lock first, and only then anything that touches the prefix.
exec 9>"$STATE/play.lock"
flock -n 9 || die "another play.sh, shaders.sh or setup.sh is running on $STATE: wait for it or close it"
check_not_running

# The arguments twice: first for the script's own settings, last so that they win over the recipe.
export_args "$@"
wine_env
load_env_file "$LINUX_DIR/recipe.env.txt"
export VICTORY_SKIP_PIPELINES
VICTORY_SKIP_PIPELINES=$(skip_list)
export VICTORY_LOG=info
# The first screens wait for "A": pressed at 40, 50, 60, 75 and 90 s from the start.
# A VICTORY_KEYS on the command line replaces this list (repeat the Enters in it).
[ "${VICTORY_LINUX_ENTERS:-1}" = 0 ] || export VICTORY_KEYS="40:Enter,50:Enter,60:Enter,75:Enter,90:Enter"
name=play-$(date +%Y%m%d-%H%M%S)
log=$LOGS/$name.txt
mkdir -p "$CAPS/$name"
# Frames 1, 2, 4, 8 .. are saved here; VICTORY_CAPTURE_WORLD=1 saves many more.
export VICTORY_CAPTURE
VICTORY_CAPTURE=$(win_path "$CAPS/$name")
export_args "$@"

# The title must be read from a fast disk: from a hard disk the scene stays without textures.
dev=$(findmnt -no SOURCE -T "$title" 2>/dev/null || true)
if [ -n "$dev" ] && [ "$(lsblk -dno ROTA "$dev" 2>/dev/null | head -1 | tr -d ' ')" = 1 ]; then
  echo "warning: '$title' is on a rotating disk ($dev): copy the title to an SSD or NVMe drive"
fi

guard=
notice=
cleanup() {
  [ -n "$guard" ] && kill "$guard" 2>/dev/null
  [ -n "$notice" ] && kill "$notice" 2>/dev/null
  server_stop
}
trap cleanup EXIT
server_start
note "wineserver: fixed one ($SERVER), pid $(server_pid)"

start=$(date '+%Y-%m-%d %H:%M:%S')
# The layer does not notice a lost card (it waits on it for ever): close the title instead.
if [ "${VICTORY_LINUX_XID_GUARD:-1}" = 1 ]; then
  if [ -n "$(journalctl -k -n 1 -q --no-pager 2>/dev/null)" ]; then
    (while sleep 2; do
      if journalctl -k --since "$start" -q --no-pager 2>/dev/null | grep -q 'Xid'; then
        echo "$(date +%T) the card reported an Xid error: closing the title" | tee "$LOGS/$name.xid"
        "$SERVER" -k
        break
      fi
    done) &
    guard=$!
  else
    echo "warning: the kernel log is not readable (journalctl -k): no Xid guard; add yourself to group systemd-journal or wheel"
  fi
fi

cmd=(timeout -s KILL "$secs" wine ./victory.exe run "$(win_path "$title/game_scarlett_master.exe")"
  --execute --console "${VICTORY_LINUX_CONSOLE:-series-s}")
if [ -n "${VICTORY_LINUX_MEM_MAX:-}" ]; then
  cmd=(systemd-run --user --scope -q -p MemoryMax="$VICTORY_LINUX_MEM_MAX" -p MemorySwapMax=8G "${cmd[@]}")
fi
note "starting $name for $secs s (log: $log; captures: $CAPS/$name)"
cd "$BIN"
# In the background so that Ctrl+C or a kill of this script reaches the trap at once;
# closing the prefix's server then closes the title.
stop=0
trap 'stop=1' INT TERM
"${cmd[@]}" > >(sed -u 's/\x1b\[[0-9;]*m//g' > "$log") 2>&1 &
game=$!
pipeline_notice "$log" &
notice=$!
rc=0
wait "$game" 2>/dev/null || rc=$?
if [ "$stop" = 1 ]; then
  note "closing the title"
  server_stop
  rc=0
  wait "$game" 2>/dev/null || rc=$?
fi
sleep 1
xid=$(journalctl -k --since "$start" -q --no-pager 2>/dev/null | grep -c 'Xid' || true)
note "$name ended: exit $rc (137 = time up or killed), Xid errors $xid"
echo "   in the world: $(grep -c 'first frame of 500 draws' "$log" || true); pipelines all made: $(grep -c 'host pipelines all made' "$log" || true); skipped-shader draws noted: $(grep -c 'skipped shader' "$log" || true)"
echo "   log: $log"
[ "$xid" = 0 ] || echo "the card reported an error: read 'journalctl -k --since \"$start\" | grep Xid' and linux/README.md, Troubleshooting"
