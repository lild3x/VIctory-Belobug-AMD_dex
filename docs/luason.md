# The `luason` branch

A Windows build of VIctory's `windows-xtx-fox` branch (the Linux/Wine NVIDIA port's Windows half) with
renderer patches from the AMD forks ported in, played on an i9-12900K, RTX 4060 Ti 16 GB and 32 GB of RAM.

**This repository contains no game files, code or assets.** You need your own copy of the game.

## What is on it

| Commit | What |
|---|---|
| Baseline | `windows-xtx-fox` as received 2026-11-26, plus GTA PC-style keys on the stand-in pad (Space jump, Shift sprint, Ctrl crouch, R reload, E interact) |
| Renderer port 1 | `VICTORY_PORT_CONSTANTS=1` (off by default): the title's 32-bit graphics heap (185 MB, its constants) opened as a host heap through a view of ours and read by the card where the title writes it. From Belobug/VIctory-Belobug-AMD 86dc109; xtx-fox's own Wine placeholder handling in `xmem` kept |
| Renderer port 2 | `VICTORY_PORT_DESCRIPTORS=1` (off by default): the title's six descriptor-record stores are patched (bytes checked first) to mark their slots; the heap sync takes the marked slots instead of scanning changed pages, with a fallback that looks at a few pages a frame. From Belobug 9997d25/4cb90be; merged into xtx-fox's own `sync_heaps` copy path (the AMD fork's in-place sync rework is not taken) |
| Port 1 ordering | `VICTORY_PORT_CONSTANTS_ORDER` (on): indirect executions whose arguments or count are read in place are clamped alone, right before they run. Fixes palms, trees and lamp-lit rooms coming and going with port 1. From avatarmanz/VIctory-7900XTX 631400f, 3e04ca0, 15c3d0e |
| Port 2 table copies | `VICTORY_PORT_COPIES=1` (off by default): the frame allocator's table copies (the title's own memcpy at +0x4d9f386/+0x4d9f54c, the 128-byte copy at +0x4d9f26e) are patched to mark their slots, so fewer records are left to the fallback. From avatarmanz 4da7c0b, 8eaf2dc, 4aeb6d0, merged onto Belobug's newer port_descriptors.rs (4ad8527) |

The ports are off unless their switch is set, so without them the build behaves as the baseline.

## Measured (same PC, Series S profile, 1920x1080, warmed pipelines)

| At 4,000-5,000 draws a frame | Baseline | Ports 1 + 2 |
|---|---|---|
| Frame rate | 7.6 fps | 9.3 fps |
| Preparing per frame | 34 ms | 25-29 ms |
| Copies per frame | 98 MB | ~80 MB |

At 500-1,800 draws: 10.4 to 11.7 fps. Port 2's fallback still finds records no patched store told of
(writers title+0x18849c, title+0x2474afc, title+0x4d9f26e and the runtime's copies); they are made when found.

## Running it

```
cargo build --release --locked -p victory
set VICTORY_PORT_CONSTANTS=1
set VICTORY_PORT_DESCRIPTORS=1
target\release\victory.exe run <your copy>\game_scarlett_master.exe --console series-s --execute
```

with the settings of `windows\recipe.env.txt` and `linux\recipe.env.txt` (as `start.cmd` sets them).
Library tests need `--features diagnostics` (the baseline's `bake::bits` tests use diagnostics-only functions).

## The flicker fix's cost, measured

In one diagnostics run with `VICTORY_AB=20,VICTORY_PORT_CONSTANTS_ORDER` (the fix flipped every 20 s in the
same scenes), the median frame time against draws a frame fitted to 72.7 ms + 13.4 us a draw with it off and
63.0 ms + 18.6 us with it on: no cost at 2,000 draws, about 14 ms (10 %) at 4,500. It stays on.
