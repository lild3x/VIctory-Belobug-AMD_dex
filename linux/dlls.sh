# The prefix's Direct3D DLLs, for setup.sh (sourced, not run).
# d3d12 and d3d12core (vkd3d-proton) and dxgi (DXVK) come from Steam's Proton
# Experimental, the build the title was tested with (experimental-11.0-20261112,
# vkd3d-proton 3.2.0). With the vkd3d-proton 3.1 release, on NVIDIA 620.73, the
# title fell within its first minute: "vkCreateComputePipelines Exception
# 0xc000001d" in the log. Those releases stay behind VICTORY_LINUX_RELEASE_DLLS=1.

VKD3D_VERSION=3.1
VKD3D_SHA256=b85ea8219b71093a3924913dd7aae6172333dc0c069983ed510816d67f02120b
DXVK_VERSION=3.1.1
DXVK_SHA256=40565b4a724aadc4433fa4e010b4b23916d9b1f1baeee64e17186db94f54e608
FXC2_COMMIT=9aba9b11079303d5577e0e3eb455f4d00f3b5946
D3DCOMPILER_SHA256=4432bbd1a390874f3f0a503d45cc48d346abc3a8c0213c289f4b615bf0ee84f3
PROTON_NAME="Proton - Experimental"

# fetch <url> <file in downloads/> <sha256>: downloads once, always checks.
fetch() {
  local out="$STATE/downloads/$2"
  mkdir -p "$STATE/downloads"
  if [ ! -f "$out" ] || ! echo "$3  $out" | sha256sum -c --status; then
    curl -fsSL --retry 3 -o "$out.part" "$1" || die "download failed: $1"
    mv "$out.part" "$out"
  fi
  echo "$3  $out" | sha256sum -c --status || die "$2 does not match its SHA-256 ($3): delete it and run again"
}

# Steam's library folders: each Steam root's steamapps, and those its libraryfolders.vdf lists.
steam_libraries() {
  local root
  for root in "$HOME/.steam/steam" "$HOME/.local/share/Steam" "$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam"; do
    [ -d "$root/steamapps" ] || continue
    echo "$root/steamapps"
    [ -f "$root/steamapps/libraryfolders.vdf" ] &&
      sed -n 's/^[[:space:]]*"path"[[:space:]]*"\(.*\)"[[:space:]]*$/\1\/steamapps/p' "$root/steamapps/libraryfolders.vdf"
  done
  return 0
}

# The Proton folder: VICTORY_LINUX_PROTON, or Proton Experimental in a Steam library.
find_proton() {
  local lib
  if [ -n "${VICTORY_LINUX_PROTON:-}" ]; then
    [ -f "$VICTORY_LINUX_PROTON/files/lib/wine/vkd3d-proton/x86_64-windows/d3d12core.dll" ] ||
      die "no vkd3d-proton in '$VICTORY_LINUX_PROTON/files/lib/wine': give the folder of a Proton build"
    printf '%s' "$VICTORY_LINUX_PROTON"
    return
  fi
  while IFS= read -r lib; do
    if [ -f "$lib/common/$PROTON_NAME/files/lib/wine/vkd3d-proton/x86_64-windows/d3d12core.dll" ]; then
      printf '%s' "$lib/common/$PROTON_NAME"
      return
    fi
  done < <(steam_libraries)
  die "no '$PROTON_NAME' found in Steam's libraries: install it in Steam (Library, Tools, 'Proton Experimental') or set VICTORY_LINUX_PROTON to a Proton folder, then run setup.sh again"
}

# The vkd3d-proton version written in a d3d12core.dll (e.g. 3.2.0).
vkd3d_version() { strings -n 5 "$1" | grep -m1 -xE '[0-9]+\.[0-9]+\.[0-9]+' || true; }

dlls_from_releases() {
  local dl="$STATE/downloads" x
  echo "warning: VICTORY_LINUX_RELEASE_DLLS=1: with vkd3d-proton $VKD3D_VERSION the title fell within its first minute on NVIDIA 620.73 (vkCreateComputePipelines Exception 0xc000001d)"
  fetch "https://github.com/HansKristian-Work/vkd3d-proton/releases/download/v$VKD3D_VERSION/vkd3d-proton-$VKD3D_VERSION.tar.zst" \
    "vkd3d-proton-$VKD3D_VERSION.tar.zst" "$VKD3D_SHA256"
  fetch "https://github.com/doitsujin/dxvk/releases/download/v$DXVK_VERSION/dxvk-$DXVK_VERSION.tar.gz" \
    "dxvk-$DXVK_VERSION.tar.gz" "$DXVK_SHA256"
  x=$(mktemp -d)
  tar -xf "$dl/vkd3d-proton-$VKD3D_VERSION.tar.zst" -C "$x"
  tar -xzf "$dl/dxvk-$DXVK_VERSION.tar.gz" -C "$x"
  cp "$x/vkd3d-proton-$VKD3D_VERSION/x64/d3d12.dll" "$x/vkd3d-proton-$VKD3D_VERSION/x64/d3d12core.dll" \
    "$x/dxvk-$DXVK_VERSION/x64/dxgi.dll" "$1/"
  rm -rf "$x"
}

dlls_from_proton() {
  local p w
  p=$(find_proton)
  w=$p/files/lib/wine
  cp "$w/vkd3d-proton/x86_64-windows/d3d12.dll" "$w/vkd3d-proton/x86_64-windows/d3d12core.dll" \
    "$w/dxvk/x86_64-windows/dxgi.dll" "$1/"
  note "d3d12, d3d12core and dxgi from $p (build: $(cat "$p/version" 2>/dev/null || echo unknown); tested: experimental-11.0-20261112)"
}

# Copies the DLLs into the prefix (replacing what an earlier setup put there).
install_dlls() {
  local sys="$PFX/drive_c/windows/system32" sum old ver
  old=$(cat "$STATE/d3d12core.sha256" 2>/dev/null || true)
  [ -n "$old" ] || [ ! -f "$sys/d3d12core.dll" ] || old=$(sha256sum "$sys/d3d12core.dll" | cut -d' ' -f1)
  if [ "${VICTORY_LINUX_RELEASE_DLLS:-0}" = 1 ]; then dlls_from_releases "$sys"; else dlls_from_proton "$sys"; fi
  ver=$(vkd3d_version "$sys/d3d12core.dll")
  note "vkd3d-proton in the prefix: ${ver:-version not found}"
  case "$ver" in
    [0-2].* | 3.[01].*) echo "warning: vkd3d-proton $ver is older than 3.2, the oldest one the title reached its world with here" ;;
  esac
  sum=$(sha256sum "$sys/d3d12core.dll" | cut -d' ' -f1)
  if [ -n "$old" ] && [ "$old" != "$sum" ]; then
    note "the d3d12core.dll the prefix had before was replaced; vkd3d-proton's pipeline cache cleared"
  fi
  # vkd3d-proton's own cache belongs to the build that wrote it.
  [ "$old" = "$sum" ] || rm -rf "$STATE/vkd3d-cache"
  echo "$sum" > "$STATE/d3d12core.sha256"
  # The layer compiles a few helper shaders with D3DCompile at run time.
  fetch "https://raw.githubusercontent.com/mozilla/fxc2/$FXC2_COMMIT/dll/d3dcompiler_47.dll" \
    d3dcompiler_47.dll "$D3DCOMPILER_SHA256"
  cp "$STATE/downloads/d3dcompiler_47.dll" "$sys/"
  note "d3dcompiler_47 (64-bit, mozilla/fxc2 at ${FXC2_COMMIT:0:12}) installed"
}
