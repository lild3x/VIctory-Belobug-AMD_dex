# VIctory on Linux (Wine, NVIDIA)

[VIctory](https://github.com/Marvisak/VIctory) is a compatibility layer that runs an
Xbox Series title on a PC from files the user supplies. This branch, `linux-xtx-fox`,
runs it on Linux under Wine, with vkd3d-proton for Direct3D 12, on an NVIDIA card.
The scripts and the Wine fix that this needs are in [linux/](linux/README.md).

> **Windows:** this is the `windows-xtx-fox` branch. It adds `start.cmd` and `warm.cmd`,
> which run the same code natively on Windows, without Wine: see [Windows](#windows).

**This repository contains no game files, code or assets.** You need your own
copy of the game. It is not affiliated with or endorsed by the game's developer
or publisher.

## Where it stands (2026-11-26)

Tested on one machine only:

| | |
|---|---|
| System | CachyOS (Arch-based), Linux kernel 7.3.5, KDE Plasma on Wayland (the title runs through XWayland) |
| Card | NVIDIA GeForce RTX 4070 12 GB, driver 620.73.04 |
| Processor | AMD Ryzen 7 7800X3D, SMT off (8 cores, 8 threads) |
| Memory | 32 GB |
| Wine | 11.22 from upstream; only `wineserver` rebuilt, with the patch in [linux/wine/](linux/wine/) |
| Direct3D DLLs | from Proton Experimental `experimental-11.0-20261112`: vkd3d-proton 3.2.0 (`d3d12`, `d3d12core`), DXVK's `dxgi` |
| Console profile | Series S |
| Ray tracing | off: 42 ray-tracing programs and the reflections' tile pass are skipped ([linux/skip-pipelines.txt](linux/skip-pipelines.txt)) |

- It starts, translates the shaders ahead of time (25,663 translated, 226 not, in
  127 s), reaches the world, and is played with keyboard and mouse (keys in
  [linux/README.md](linux/README.md#keys)).
- Speed, with the diagnostics build and warm caches:

  | Scene | fps | Time a frame (draws a frame) |
  |---|---|---|
  | First mission | 15-16 | 63.5 ms (2,300-3,100); 67.0 ms (3,100-4,000) |
  | Heavier scenes | 13-14 | 72.9 ms (4,000-5,200) |

- **The goal of 30 fps is not reached.** The frame is held back by preparation work
  on the title's thread that submits, not by the card: the card works for about
  6 ms a frame.
- 0 card errors (Xid) in the validation runs of 2026-11-26.
- With the vkd3d-proton 3.1 release the title falls in its first minute
  (`vkCreateComputePipelines`, exception 0xc000001d). This is why `setup.sh` takes
  the DLLs from Proton Experimental.
- First runs with a new prefix: the picture is black or incomplete, at 1.5-2 fps, for
  minutes, while the driver builds ~1,300 pipelines (about 5 a second here: after
  200 s of the third short run 228 were still being made). Once built, they stay in
  the driver's cache.

## Install and run on Linux

You need an x86-64 processor with AVX2, 32 GB of RAM, an NVIDIA card with its Vulkan
driver, Wine 11.22 from upstream (Wine Staging is refused), Steam with Proton
Experimental installed (only its DLLs are used), the build tools listed in
[linux/README.md](linux/README.md#requirements), and your copy of the title on an
SSD or NVMe drive (the folder with `game_scarlett_master.exe` and `shaders.rpf`).

```sh
git clone --branch linux-xtx-fox <repository URL> victory && cd victory
bash linux/setup.sh                        # wineserver fix, the layer, the Wine prefix, the DLLs
bash linux/shaders.sh /path/to/the/title   # the shaders, once per build of the layer
bash linux/play.sh /path/to/the/title      # play
```

Requirements, times, keys, settings and troubleshooting: [linux/README.md](linux/README.md).

## What is not in this repository

- **No built `victory.exe`.** On Linux, `linux/setup.sh` builds it. The ZIP linked
  in [docs/README-7900xtx.md](docs/README-7900xtx.md) belongs to an upstream fork,
  not to this repository.
- **Nothing of the title.** You need your own copy. See
  [docs/asset-policy.md](docs/asset-policy.md).

## Windows

The `windows-xtx-fox` branch is `main` with two scripts that run it natively on
Windows, without Wine: **run `warm.cmd` once, then `start.cmd` to play.** Nothing of
the layer's code is changed but one thing in how it takes the mouse (below); its
settings for Windows are in [windows/recipe.env.txt](windows/recipe.env.txt).

Tried on one PC only: Windows 11, GeForce RTX 5080 16 GB (driver 32.0.16.1656),
a 16-core Ryzen 9, 32 GB, the Series S profile, the release build
(`cargo build --release`, no diagnostics). On 2026-11-26, at commit `38c8d349`:

- It finds the title, builds the layer (about a minute), translates the shaders
  (25,663 translated, 226 not, in 78 s) and reaches the world about 60 s after the
  start, with Enter pressed for the first screens.
- With warm caches the opening holds 11-20 fps at 1,600-6,000 draws a frame (single
  frames far longer while it streams), and no
  pipeline is left to make (`made=0`, 2,714 loaded from the library). The title's
  process takes 22-25 GB: 32 GB is tight.
- The late-upload fix works here too: in a run of 150 s, 70 late uploads, 70 put
  back, 0 left (`copy restore:` lines).
- Nothing longer than a few minutes was run. Ray tracing is off, as on Linux.
- These figures are from before `windows/recipe.env.txt`: they were measured with
  the Linux recipe alone. With the file's settings nothing was measured on this PC.

`start.cmd`:

- finds your copy of the title (`game_scarlett_master.exe`): `VICTORY_GAME_DIR`,
  where it was last time, the usual folders of every drive, three folders deep on
  every drive and in your user folder, and at last whole drives (minutes).
  `start.cmd /find` only says where it is; `start.cmd "D:\path\to\the\game"` names it;
- builds `target\release\victory.exe` if it is not built yet. This needs the pinned
  Rust toolchain and the MSVC build tools with a Windows SDK;
- translates the title's shaders once per build of the layer;
- starts the title with the settings of [windows/recipe.env.txt](windows/recipe.env.txt)
  over those the Linux scripts play with ([linux/recipe.env.txt](linux/recipe.env.txt)
  and [linux/skip-pipelines.txt](linux/skip-pipelines.txt), as `linux/play.sh`). A
  `VICTORY_...` variable set before the start wins over both. `start.cmd /?` lists
  the rest. The Windows file comes from a fork tried on an i5-13600K (20 threads)
  with an RTX 5070 12 GB, and differs from the Linux recipe in this:
  - list calls are translated by 8 threads of ours (`VICTORY_THIN=1`,
    `VICTORY_JOIN_PARTS=8`), with uploads not sent ahead, so that the late-upload
    fix still covers them;
  - the card's memory and the PC's are kept apart: every title buffer from 64 KiB
    up (`VICTORY_CARD_BUFFERS_MIN_KB=64`, where the Linux recipe has 1 MiB) and up
    to 1024 MiB of windows outside buffers (`VICTORY_CARD_WINDOWS_MB`) have their
    copies in the card's own memory, and the texture queue leaves room for them;
  - `VICTORY_LEVELS_ON_DEMAND=1` (textures take the card's memory level by level) is
    left out since 2026-11-26: on a card of 12 GB, under Wine, the settings with it
    filled the card and faces came without textures; not tried on Windows;
  - `VICTORY_RT_RESOLVE=0`: ray tracing is not supported yet (no structure builder),
    so the ~1,000 pipelines that shade ray-tracing hits are neither made nor run
    (660-890 draws a frame in the opening, whose interior stays lit);
  - `VICTORY_AMBIENT_AIR=1.5`.
- sets the most title buffers kept on the card (`VICTORY_CARD_BUFFERS_MB`) from this
  PC's graphics card (`scripts\pc.ps1`): 2048 MiB up to 12 GB, the number both the
  Linux recipe and the fork measured on cards of 12 GB (a quarter, 3056, cost an
  RTX 5070 12 GB 81.0 ms a frame against 73.0), and above that a quarter of
  the card's memory, 8192 at most (the layer's own rule for big cards). That is
  4075 on a card of 16 GB.
  `start.cmd /tune` measures it on the PC instead: the title starts by itself once
  for each number tried (1024 to 8192 MiB, as far as a third of the card's memory;
  about four minutes each), the same 90 s of the opening are timed by the layer's own
  frame lines, and a number is kept for that card when its frames are more than 3 %
  shorter than the rule's. When the title never holds as many MiB of buffers on the
  card as the least number tried, none of them can matter in that scene and the
  rule's stays. Only the opening is measured, and only an idle PC gives numbers that
  mean something (`scripts\tune.ps1`).
  Not run to its end yet: only its start and its reading of the title's lines
  were tried. It reads only the lines the title wrote since its last look (it used to
  read the whole log again every 5 s, a core taken from the frames it measured).
- finds the card and whether the driver's pipelines are made (below) in one
  PowerShell call a start (`scripts\found.ps1`), and keeps what it found in
  `%LOCALAPPDATA%\VIctory\found.txt` until the layer's build, the graphics driver,
  a `/tune` result or the warm change: then CIM and the layer are not asked again.
  With more than one graphics card it says so: the layer takes the adapter Windows
  gives first, which may not be the one its buffers were sized for.

Every play of `start.cmd` keeps a folder of its own, `%LOCALAPPDATA%\VIctory\logs\<date>-<time>`
(`scripts\session.ps1`; the window shows the same lines as before):

- `log.txt`, the layer's whole log at info with its memory lines (`VICTORY_MEM_DEBUG=1`),
  which Windows writes straight to the file; `out.txt`, its stdout;
- `pc.txt`: Windows, processor, memory, every card with its driver and its largest memory
  window (resizable BAR), the disks; `env.txt`: every `VICTORY_*`, `VKD3D_*` and `RUST_*` the
  layer started with, in quotes, and those set before the start; `run.txt`: the layer's
  build (size, date, commit), the command line, start, end and exit code; the recipe's files;
- what the layer writes there when something goes wrong (`VICTORY_CRASH_DIR`, off with
  `VICTORY_CRASH_LOG=0`): `crash-<pid>.txt`, `crash-<pid>.dmp`, `hang-<pid>-<n>.txt`.

At the end one line says whether something went wrong. If so (with `/debug` and `/diag`:
always), the folder is packed into `VIctory-<date>-<time>.zip` beside it and Explorer shows
it: **that zip is what to send back.** The user's and the PC's names, their folders and the
PC's serial numbers are taken out of every text file; a file where that fails is renamed
`...-NOT-CLEANED.txt` and left out. A dump (`.dmp`) cannot be cleaned: the window says so,
and it can be taken out of the zip before sending. A run whose window was closed before the
title ended is packed at the next start. The newest 10 folders are kept
(`VICTORY_LOGS_KEEP`), and older ones with a crash or a hang as long as they are among the
newest 10 of those (`VICTORY_LOGS_KEEP_CRASHES`). `python3 -I tools/crash-report.py
<zip or folder>` says what went wrong: the outcome, where and the stack, the last 30 calls,
the switches not as the recipe has them, the card and its memory, the last warnings. None of
this was run on Windows yet.

`/debug` and `/diag` also keep the title's calls into our modules for the crash report
(`VICTORY_CALLS_TITLE=1`: a stub on every import, off in a plain play, not played with yet).
`/debug` runs the build `start.cmd` plays with;
the release has no device-removed breadcrumbs (`VICTORY_D3D12_DRED`), and
`start.cmd /diag` is `/debug` with the diagnostics build, `target\diag\victory.exe`
(built if it is not: `cargo build --profile diag --features diagnostics`). It shares the
release's shader cache; whether the driver's own cache serves it as warm as the release
was not tried.

`warm.cmd` makes the driver's pipelines ahead of time. Without it the first runs are
black or incomplete at about 2 fps for minutes, as on Linux (above): here ~1,000
pipelines were being made at once, and each frame waited up to 500 ms for them.

1. The title starts once by itself and loads for about five minutes (leave its
   window alone) with `VICTORY_PIPELINE_BOOK=1`, so that the 83,580 pipelines it
   creates are written down; then it is closed.
2. `victory warm` makes them all, in processes of their own at idle priority: 15
   minutes here (21 processes, none failed). It can be stopped and goes on next time.

What it made stays in the driver's cache on disk. It is needed again after a new
graphics driver or a change of the shader translator (the layer tells: after this
branch's last commit nothing had to be made again), and `start.cmd` asks (Y/N)
whether to do it first when it is not done.

The window can be moved and sized with the mouse: the layer no longer takes the mouse
while the window is moved or sized, nor with the click on its title bar or border
that gives it focus. Before, that click confined the cursor to the picture below the
title bar, the window being dragged followed it, and it slid to the bottom of the
screen. With the window focused the mouse is the title's, as before: F8 lets it go.

`linux-xtx-fox` itself is developed and tested on Linux only. The upstream forks'
Windows instructions (build, `Play-VIctory.cmd`, `scripts\play.ps1`) are in
[docs/README-7900xtx.md](docs/README-7900xtx.md); they were written for those forks.
`Play-VIctory.cmd` has other settings than `start.cmd` (among them
`VICTORY_UPLOAD_AHEAD=1`, which the late-upload fix does not cover) and no default
game folder: set `VICTORY_GAME_DIR`.

## Known problems

- Not 30 fps (above).
- Faces or clothes showed as blocks of noise when a texture upload arrived after the
  copy of the texture's processed version (almost always, in the opening scene). The
  fix is now on by default (`VICTORY_COPY_RESTORE=0` turns it off): 4 short runs and
  a long one were clean, with no upload left over a copy. If noise still shows, keep
  the log: its `copy restore:` lines say whether an upload was left (`left=`).
- A hoodie stays white in one scene (being studied).
- The pause menu's background is blotchy.
- The minimap is empty.
- Without skipping the reflections' tile pass, the irises are purple. So it is
  skipped by default, and reflections indoors are poorer
  (`VICTORY_LINUX_REFLECTIONS=1` runs it).
- Ray tracing is off (above), and the first runs with a new prefix are black for
  minutes (above).

## What is different here

This branch is the RX 7900 XTX fork with Linux work on top and the cool_fox fork
merged in. From `git log`:

- **The two forks merged** (`84387bc3`): cool_fox's residency guard, TablePlan,
  fallback heaps, Wave32 lowering, WaitOnAddress fence waits and its other changes
  come in. Its defaults that could change the picture, or that read the host's
  memory as Windows reports it, are switches here (`877fc41f`): `VICTORY_RT_RESOLVE=0`,
  `VICTORY_ACTIVATE_RAYS=0`, `VICTORY_RESIDENCY=0`.
- **Known holes of the title's memory under Wine** (`ebfbc362`): Wine does not answer
  the `MemoryRegionInformationEx` class, so the runtime tells which reservations it
  made as placeholders, and a block in them that no view holds counts as a hole. On
  Windows the host is asked as before.
- **The skip list in every build** (`e5b80447`): `VICTORY_SKIP_PIPELINES` works
  without the diagnostics feature, and a pipeline is looked up in the list once, when
  it is made, not at every draw.
- **The late upload fix** (`767ff902`, `VICTORY_COPY_RESTORE`, on by default; `0`
  turns it off, `count` in builds with diagnostics only counts): when
  an upload recorded in another list before the card's copy into a texture is
  submitted after it, a small list right behind that upload copies back what the
  copy wrote.
- **Objects let go are destroyed 64 submissions later on hosts of 32 GiB or less
  too** (`4dbcabcd`): 16 won no frame time.
- **The `linux/` package** (`4fab8b98` and the commits after it): the setup, shader
  and play scripts, the `wineserver` patch that keeps a process's memory views in a
  tree instead of a list, the recipe of settings, the skip list, and the Direct3D DLLs
  taken from Proton Experimental.
- **Earlier Linux work, before the merge**: mouse and keyboard as the stand-in pad
  (`1c0620ce`), the present's extra planes laid over the first as the console's
  display does (`e1f922c1`), one back edge per loop header so that dxil-spirv does
  not recurse forever (`71fa54ea`), the host pipeline library made from a null blob
  under Wine (`fcd82c30`), dynamic descriptor slots given back when a submission
  lands (`c781fbcd`).

## Where it comes from

- [VIctory](https://github.com/Marvisak/VIctory) by Marvisak and its contributors.
- [fxceless/victory-fork](https://github.com/fxceless/victory-fork), a fork of it.
  Its README: [docs/README-fxceless.md](docs/README-fxceless.md).
- [avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX), a fork
  of fxceless' for an RX 7900 XTX on Windows. This branch starts from its `0a435665`.
  Its README: [docs/README-7900xtx.md](docs/README-7900xtx.md).
- cool_fox by codec_d, a fork of VIctory-7900XTX at the same commit, merged here at
  its `f4b48ad7`.

The people whose work these forks carry are named in the Credits of
[docs/README-7900xtx.md](docs/README-7900xtx.md#credits) and
[docs/README-fxceless.md](docs/README-fxceless.md#credits). The history is kept, and
commits taken from elsewhere name the commit and its author.

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE); the one file that is not
covered is named in [docs/asset-policy.md](docs/asset-policy.md).
