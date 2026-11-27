# Running VIctory on Linux (Wine + vkd3d-proton, NVIDIA)

VIctory is a Windows program. On Linux it runs under Wine, with vkd3d-proton for
Direct3D 12. This folder has what that needs:

- `setup.sh` checks the machine, builds a fixed `wineserver` for your Wine, builds
  the layer, and makes a Wine prefix.
- `shaders.sh` translates the title's shaders ahead of time.
- `play.sh` runs the title.
- `recipe.env.txt` (the layer's settings), `skip-pipelines.txt` (shader programs left
  out) and `wine/0001-…patch.txt` (the `wineserver` fix).

You need your own complete copy of the title. Nothing of it is in this repository
(see [docs/asset-policy.md](../docs/asset-policy.md)).

## Where it stands (2026-11-26)

Measured on one machine: CachyOS (Linux 7.3), RTX 4070 12 GB (driver 620.73),
Ryzen 7 7800X3D, 32 GB of RAM, Wine 11.22, the Series S profile, scene at 1280x720.

- **What works:** it reaches the open world. The longest session was 38 minutes with
  no card error. Speed: 15-16 fps in the first mission and ~13 fps in the open world.
  The processor is the limit. Mouse and keyboard work, and so does a real controller.
- **Ray tracing is off:** there is no structure builder.
- **Known faults:**
  - A face or a piece of clothing in coloured or grey noise, seen in most runs, is
    fixed by default now (`VICTORY_COPY_RESTORE`; `=0` turns the fix off). If it
    still shows, close the title, start it again and keep the log.
  - The minimap is empty.
  - The pause menu's background is blotchy.
  - The first runs with a new prefix are black or incomplete at 1.5-2 fps while the
    driver builds ~1,300 pipelines: after 200 s of the third run 228 were still being made.
  - The Series X profile does not fit in 32 GB.
- **Which DLLs:** d3d12, d3d12core (vkd3d-proton) and dxgi (DXVK) come from Steam's
  Proton Experimental (tested: 11.0-20261112). With the vkd3d-proton 3.1 release the
  driver failed to make a pipeline before the world (exception 0xc000001d in
  `vkCreateComputePipelines`), so the releases are opt-in only (`VICTORY_LINUX_RELEASE_DLLS=1`).

## Requirements

- An x86-64 processor with AVX2, 32 GB of RAM, and an NVIDIA card with 12 GB. That
  card is the only one tested; see "Other machines".
- A recent kernel. 7.3 was tested; Wine's fast write-watch needs 6.7 or later.
- The NVIDIA driver with Vulkan.
- Steam with the tool "Proton Experimental" installed (Library, Tools; tested:
  `experimental-11.0-20261112`). Only its DLLs are used, not Steam.
- Wine 11.22 from upstream. The server patch is tested on this version only, and Wine
  Staging is refused.
- To build: git, curl, zstd, gcc, make, bison, flex, clang, lld, llvm, rustup and
  cargo-xwin. Running needs systemd's `journalctl`, and `systemd-run` for the memory
  cap.

On Arch or CachyOS:
```sh
sudo pacman -S --needed wine base-devel git curl zstd clang lld llvm rustup vulkan-icd-loader nvidia-utils
rustup default stable
cargo install --locked cargo-xwin
```

Other distributions: the same tools under their names, and upstream Wine 11.22 (WineHQ).

## Install and first run

1. **Copy the title to an SSD or NVMe drive.** From a hard disk the scene stays
   without textures. The folder must hold `game_scarlett_master.exe` and
   `shaders.rpf`.
2. **Clone and set up.** Run from the repository's root:

   ```sh
   git clone --branch <the branch with this folder> <repository URL> victory
   cd victory
   bash linux/setup.sh
   ```

   `setup.sh` does not install system packages. If something is missing, it stops and
   prints the command. It then does four things:
   - clones Wine's source at your version's tag, applies the patch, and builds only
     `wineserver`;
   - builds the layer:
     `cargo xwin build --profile diag -p victory --features diagnostics --locked --target x86_64-pc-windows-msvc`.
     the first build fetches the pinned Rust toolchain and the MSVC libraries;
   - creates the prefix;
   - copies vkd3d-proton and DXVK's dxgi from Proton Experimental, and downloads
     `d3dcompiler_47` (checked against its SHA-256).

   Everything goes into one state folder, `~/.local/share/victory-linux`. Set
   `VICTORY_LINUX_HOME=/other/folder` before every command to use another one.
3. **Translate the shaders:** `bash linux/shaders.sh /path/to/the/title`. Do this once
   per build of the layer. It can be stopped and run again.
4. **Play:** `bash linux/play.sh /path/to/the/title`. The first run is the slow one
   (see "Where it stands"). The script presses Enter for the first screens.

Times on the tested machine (Rust toolchain and crates already downloaded, fast network):

| Step | Time |
|---|---|
| setup.sh: wineserver / layer / prefix with downloads | 39 s / 74 s / 17 s |
| shaders.sh | 127 s (25,663 shaders) |
| play.sh, new prefix: start to the world | 40-60 s, then black or incomplete for minutes (above) |

`play.sh <title> [minutes | <n>s] [VAR=value …]` runs for 120 minutes unless you give
a time (`30` minutes, `200s` seconds), then it closes the title. A `VAR=value` on the
command line wins over `recipe.env.txt`. Logs go to `<state>/logs/play-<date>.txt`, and
frames 1, 2, 4, 8 … to `<state>/captures/play-<date>/` (`VICTORY_CAPTURE_WORLD=1`: every
16th before the world, every 8th in it). At the end `play.sh` prints the exit code (137:
time up), the card's Xid errors, whether the world was reached and whether every
pipeline had been made.

## Keys

The keyboard and mouse drive a virtual controller.

| Key | Controller |
|---|---|
| W A S D | move |
| mouse, or I J K L | look |
| Space, Enter | A |
| Left Ctrl, Backspace | B |
| R, X | X |
| E, F, Y | Y |
| Tab | LB |
| Q | RB |
| left mouse button | RT (shoot) |
| right mouse button, Z | LT (aim) |
| Left Shift | L3 (sprint) |
| C, H, middle mouse button | R3 |
| M | View |
| Esc, P | pause menu |
| arrows | d-pad |
| F7 | driving mode (W accelerates with RT, S brakes with LT) |
| F8 | release or take back the mouse |

## Settings

| Variable | What it does |
|---|---|
| `VICTORY_LINUX_HOME` | the state folder: prefix, caches, logs, built binaries |
| `VICTORY_LINUX_GPU="RTX 4070"` | use only the card whose name holds this text (vkd3d-proton and DXVK filters); useful with a second GPU |
| `VICTORY_LINUX_MEM_MAX=18G` | cap the title's memory with `systemd-run` (plus 8G of swap) so that the desktop survives. Recommended on 32 GB |
| `VICTORY_LINUX_ENTERS=0` | do not press Enter for the first screens |
| `VICTORY_LINUX_REFLECTIONS=1` | run the reflections' tile pass. Indoor reflections are sharper, but without ray tracing the eyes turn purple |
| `VICTORY_LINUX_XID_GUARD=0` | do not close the title at the card's first Xid error |
| `VICTORY_LINUX_CONSOLE=series-x` | the Series X profile. It does not fit in 32 GB |
| `VICTORY_LINUX_PROTON=<Proton folder>` | (`setup.sh`) the Proton build to take d3d12, d3d12core and dxgi from, when it is not in the usual Steam folders |
| `VICTORY_LINUX_RELEASE_DLLS=1` | (`setup.sh`) the pinned vkd3d-proton 3.1 and DXVK 3.1.1 releases instead: did not reach the world here |
| `VICTORY_LINUX_ANY_WINE=1` | (`setup.sh`) build the server for a Wine version it was not tested on |
| `VICTORY_RT_RESOLVE=0 VICTORY_ACTIVATE_RAYS=0` | leave out two ray-tracing passes that run without a structure builder. Small gain (~0.4 fps), and the interiors stay lit |
| `VICTORY_KEYS=<s>:<key>,…` | scripted keys, in seconds from the start. They replace the five Enters, so repeat `40:Enter,50:Enter,60:Enter,75:Enter,90:Enter` |

## Troubleshooting

- **~1 fps, `wineserver` at 70-90 % of a core.** The stock `wineserver` keeps a
  process's memory views in a list. The layer maps about 150,000 of them, and every
  map and unmap walks the whole list. The patch in `wine/` keeps them in a tree
  instead: from 0.9 to 5.4 fps in the same scene. `play.sh` uses the server that
  `setup.sh` built, and the log line `wineserver: fixed one` says it did. If the
  game is still at ~1 fps, check for a stray server.
- **Why `play.sh` starts the server itself.** `WINESERVER=` is ignored when
  `/usr/bin/wineserver` exists, because Wine always runs the server next to its own
  binary. So `play.sh` first starts the fixed server, persistent (`-p`), on the
  prefix, and every Wine process of the prefix uses it.
- **No textures, grey or untextured scene.** The title is on a hard disk. Copy it
  to an SSD or NVMe drive; `play.sh` warns about rotating disks.
- **Leave `VKD3D_CONFIG` at `no_descriptor_heap`** (`common.sh` sets it). A run
  without it made vkd3d-proton mark its pipeline cache on disk as incompatible. On
  NVIDIA the host view heap is capped at about 1,000,000 views anyway.
- **The title's process is called `main`,** not `victory.exe`. To see whether it
  runs, use `pgrep -f '^\./victory\.exe run'`.
- **Always close through the script** (Ctrl+C in its terminal, or quit from the
  title). It also stops the prefix's `wineserver`. Never start two runs in one
  prefix: `play.sh` refuses to, because the second run's server would close the
  first. Never run other Wine programs in this prefix while the title runs.
- **Black screen for minutes on the first run.** The driver is making pipelines.
  Wait. The log says `host pipelines all made` when they are done. Busy processors
  (compiles, other heavy programs) make this much longer.
- **The title freezes and then closes.** The title has its own watchdog: after about
  30 s stuck, it ends itself on purpose (exit 5). Look at the end of the log.
- **A card error (Xid in `journalctl -k`).** The layer does not notice a lost card, so
  `play.sh` closes the title at the first Xid. Start again. If it repeats with the
  same setting, remove that setting.
- **Face or clothing noise.** The fix for it is on by default: check that
  `VICTORY_COPY_RESTORE=0` is not set. If it shows anyway, restart the title and keep
  the log; its `copy restore:` lines say whether an upload was left over a copy.
- **`vkCreateComputePipelines Exception 0xc000001d` at the end of the log, title gone
  in the first minute.** The prefix has vkd3d-proton 3.1 (a setup made before Proton
  Experimental became the source, or `VICTORY_LINUX_RELEASE_DLLS=1`). Install Proton
  Experimental in Steam and run `bash linux/setup.sh` again: it replaces the DLLs.

## Other machines

- **Another Wine version.** The patch only touches `server/mapping.c`,
  `server/process.c` and their headers, and the server protocol is unchanged.
  With `VICTORY_LINUX_ANY_WINE=1`, `setup.sh` builds it for your tag if it applies.
  A distribution's own Wine (Staging, Proton-like patch sets) can speak another
  server protocol than the tag; then the game's processes refuse the server.
- **AMD cards.** Untested here. RADV's pipeline cache is pointed at the state folder
  too. The upstream authors play on an RX 7900 XTX under Windows. On AMD,
  `VICTORY_CARD_AWAKE=1` (their value) may be fine, and the recipe's NVIDIA-specific
  choices may not be needed.
- **Other distributions.** The scripts need bash, coreutils, util-linux (`flock`,
  `findmnt`, `lsblk`) and systemd. Without `journalctl -k` access (group
  `systemd-journal` or `wheel`) there is no Xid guard.
