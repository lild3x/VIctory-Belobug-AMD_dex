#!/usr/bin/env bash
# usage: linux/shaders.sh <title folder> [jobs]
# Translates every shader of the title's shader archive (shaders.rpf) into the
# layer's shader cache ahead of time, on the real card (the translation asks the
# card for its wave width and view limits, as the title's run does), so that no
# run has to. Once per build of the layer; it can be stopped and run again.
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"

title=${1:-}
check_title_dir "$title"
[ -f "$title/shaders.rpf" ] || die "no shaders.rpf in '$title': is this the complete copy of the title?"
jobs=${2:-$(($(nproc) > 2 ? $(nproc) - 2 : 1))}
case "$jobs" in '' | *[!0-9]*) die "jobs must be a number, not '$jobs'" ;; esac
check_setup_done

exec 9>"$STATE/play.lock"
flock -n 9 || die "a play.sh or setup.sh is running on $STATE: wait for it to end"
check_not_running

wine_env
load_env_file "$LINUX_DIR/recipe.env.txt"
export VICTORY_LOG="${VICTORY_LOG:-info}"
log=$LOGS/shaders-$(date +%Y%m%d-%H%M%S).txt
trap server_stop EXIT
server_start

note "translating with $jobs jobs into $CACHE (log: $log)"
t0=$(date +%s)
cd "$BIN"
# Into a file, not a pipe: Wine's own processes (services.exe) keep the output
# open as long as the persistent server runs, so a pipe would never end.
rc=0
wine ./victory.exe shaders --jobs "$jobs" "$(win_path "$title/shaders.rpf")" > "$log.raw" 2>&1 || rc=$?
sed 's/\x1b\[[0-9;]*m//g' "$log.raw" > "$log" && rm -f "$log.raw"
note "exit $rc after $(($(date +%s) - t0)) s"
grep -E "host wave lanes|shaders in the cache, .* do not translate" "$log" | cut -c1-240 || true
[ "$rc" = 0 ] || die "the translation failed (exit $rc): read $log"
echo "Next: bash linux/play.sh '$title'"
