#!/usr/bin/env bash
# usage: linux/setup.sh
# Checks the requirements, builds the fixed wineserver for the installed Wine and
# the layer, and makes the Wine prefix with vkd3d-proton, DXVK's dxgi and
# d3dcompiler_47. Safe to run again: done steps are skipped, the layer is rebuilt.
# Environment: VICTORY_LINUX_HOME (state folder), VICTORY_LINUX_PROTON (the Proton
# folder to take d3d12, d3d12core and dxgi from; else Proton Experimental is looked
# for in Steam's libraries), VICTORY_LINUX_RELEASE_DLLS=1 (the vkd3d-proton 3.1 and
# DXVK 3.1.1 releases instead: see linux/dlls.sh), VICTORY_LINUX_ANY_WINE=1 (a Wine
# version not tested).
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
. "$(dirname "${BASH_SOURCE[0]}")/dlls.sh"

WINE_GIT=https://gitlab.winehq.org/wine/wine.git
# Wine versions the server patch was built and tested on: version -> commit of the tag.
declare -A WINE_TAGS=([11.22]=9f8c4ae4d35c7ff4153267aba9618c026f5f5583)
PATCH=$LINUX_DIR/wine/0001-server-Keep-process-memory-views-in-a-rbtree.patch.txt

check_requirements() {
  local missing=() c
  for c in wine wineboot git curl sha256sum tar zstd gcc make bison flex clang lld-link llvm-lib strings \
    cargo rustup flock pgrep journalctl; do
    command -v "$c" >/dev/null || missing+=("$c")
  done
  cargo xwin --version >/dev/null 2>&1 || missing+=(cargo-xwin)
  if [ ${#missing[@]} -gt 0 ]; then
    echo "missing: ${missing[*]}" >&2
    echo "On Arch or CachyOS:  sudo pacman -S --needed wine base-devel git curl zstd clang lld llvm rustup" >&2
    echo "then:                rustup default stable && cargo install --locked cargo-xwin" >&2
    die "install what is missing (see linux/README.md, Requirements) and run this again"
  fi
  grep -qw avx2 /proc/cpuinfo || die "this processor has no AVX2: the layer needs it"
  local ram_gib
  ram_gib=$(awk '/MemTotal/ {print int($2 / 1048576)}' /proc/meminfo)
  [ "$ram_gib" -ge 30 ] || echo "warning: ${ram_gib} GiB of RAM; the Series S profile used up to ~15 GiB here, 32 GiB is what was tested"
  if command -v nvidia-smi >/dev/null && nvidia-smi -L >/dev/null 2>&1; then
    note "card: $(nvidia-smi --query-gpu=name,driver_version,memory.total --format=csv,noheader | head -1)"
  else
    echo "warning: no NVIDIA card found (nvidia-smi); only an NVIDIA card was tested (see linux/README.md)"
  fi
  command -v systemd-run >/dev/null || echo "warning: no systemd-run: VICTORY_LINUX_MEM_MAX will not work"
}

wine_version() {
  local v
  v=$(wine --version)
  case "$v" in *taging*) [ "${VICTORY_LINUX_ANY_WINE:-0}" = 1 ] ||
    die "$v is Wine Staging: its server protocol may differ from the upstream tag; use upstream Wine or set VICTORY_LINUX_ANY_WINE=1" ;; esac
  v=${v#wine-}
  printf '%s' "${v%% *}"
}

build_server() {
  local ver=$1 stamp="$BIN/wineserver.version" src="$STATE/wine-src" bld="$STATE/wine-build" prefix
  if [ -x "$SERVER" ] && [ "$(cat "$stamp" 2>/dev/null)" = "$ver" ]; then
    note "fixed wineserver for Wine $ver already built"; return
  fi
  if [ -z "${WINE_TAGS[$ver]:-}" ] && [ "${VICTORY_LINUX_ANY_WINE:-0}" != 1 ]; then
    die "Wine $ver is not one the server patch was tested on (${!WINE_TAGS[*]}); set VICTORY_LINUX_ANY_WINE=1 to try it anyway"
  fi
  note "building the fixed wineserver for Wine $ver (log: $LOGS/setup-wineserver.log)"
  rm -rf "$src" "$bld"
  git -c advice.detachedHead=false clone -q --depth 1 --branch "wine-$ver" "$WINE_GIT" "$src" \
    > "$LOGS/setup-wineserver.log" 2>&1 ||
    die "cannot clone tag wine-$ver from $WINE_GIT: check the network and that the tag exists"
  if [ -n "${WINE_TAGS[$ver]:-}" ] && [ "$(git -C "$src" rev-parse HEAD)" != "${WINE_TAGS[$ver]}" ]; then
    die "tag wine-$ver is not the commit ${WINE_TAGS[$ver]}: refusing an unknown source"
  fi
  git -C "$src" apply --check "$PATCH" || die "the server patch does not apply to Wine $ver: use Wine ${!WINE_TAGS[*]}"
  git -C "$src" apply "$PATCH"
  # Same install prefix as the system Wine, so the server finds its nls files.
  prefix=$(dirname "$(dirname "$(realpath "$(command -v wine)")")")
  mkdir -p "$bld" "$BIN"
  (cd "$bld" && "$src/configure" --prefix="$prefix" --enable-win64 --disable-tests --without-x --without-freetype &&
    make -j"$(nproc)" server/wineserver) >> "$LOGS/setup-wineserver.log" 2>&1 ||
    die "the wineserver build failed: read $LOGS/setup-wineserver.log (a missing -dev package is the usual cause)"
  cp "$bld/server/wineserver" "$SERVER"
  echo "$ver" > "$stamp"
  rm -rf "$src" "$bld"
}

build_layer() {
  note "building the layer (cargo xwin, profile diag, feature diagnostics; log: $LOGS/setup-cargo.log)"
  (cd "$REPO_DIR" && cargo xwin build --profile diag -p victory --features diagnostics --locked \
    --target x86_64-pc-windows-msvc) > "$LOGS/setup-cargo.log" 2>&1 ||
    die "the layer does not build: read the end of $LOGS/setup-cargo.log"
  mkdir -p "$BIN"
  cp "$REPO_DIR/target/x86_64-pc-windows-msvc/diag/victory.exe" "$EXE"
  note "victory.exe copied to $EXE"
}

make_prefix() {
  if [ ! -f "$PFX/system.reg" ]; then
    note "creating the Wine prefix $PFX"
    mkdir -p "$PFX"
    export WINEPREFIX="$PFX" WINEDEBUG=-all
    "$SERVER" -k 2>/dev/null || true
    # Persistent for 5 s after the last client, so -w returns once wineboot is done.
    "$SERVER" -p5 || die "the fixed wineserver does not start"
    WINEDLLOVERRIDES="mscoree,mshtml=" wineboot -i > "$LOGS/setup-wineboot.log" 2>&1 ||
      die "wineboot failed: read $LOGS/setup-wineboot.log"
    "$SERVER" -w
  fi
  [ -d "$PFX/drive_c/windows/system32" ] || die "the prefix $PFX has no system32: delete it and run again"
  install_dlls
}

mkdir -p "$STATE" "$LOGS"
exec 9>"$STATE/play.lock"
flock -n 9 || die "a play.sh or setup.sh is running on $STATE: wait for it to end"
check_requirements
if [ "${VICTORY_LINUX_RELEASE_DLLS:-0}" != 1 ]; then
  proton=$(find_proton)
  note "Proton for the Direct3D DLLs: $proton"
fi
ver=$(wine_version)
note "Wine $ver, state folder $STATE"
t0=$(date +%s)
build_server "$ver"
t1=$(date +%s)
build_layer
t2=$(date +%s)
make_prefix
t3=$(date +%s)
note "done: wineserver $((t1 - t0)) s, layer $((t2 - t1)) s, prefix $((t3 - t2)) s"
echo "Next: bash linux/shaders.sh <title folder>, then bash linux/play.sh <title folder>"
