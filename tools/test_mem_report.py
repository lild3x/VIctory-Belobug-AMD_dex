"""Tests of tools/mem-report.py: python3 -I tools/test_mem_report.py"""
import importlib.util
import io
import sys
import tempfile
import unittest
from pathlib import Path

# No __pycache__ beside the tools: the repository's asset policy refuses binary files.
sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location("mem_report", Path(__file__).with_name("mem-report.py"))
mem = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mem)

NEW = """\
2026-11-26T20:00:00.000000Z  INFO victory_loader::tls: static TLS redirected
victory-mem t=400 env thin_asked=1 rt_resolve_left_out=1 keep_freed=0 levels_asked=1 untrimmed=VICTORY_RT_RESOLVE
victory-mem t=900 phase name=device
victory-mem t=1500 phase name=pipeline_library
victory-mem t=5000 switches thin_asked=1 thin_on=1 keep_freed=0 levels_asked=1 levels_on=0 \
tier=4 held_only=1 card_buffers=1 buffers_room_kept=1 budget_mb=9858 untrimmed=VICTORY_RT_RESOLVE
victory-mem t=6000 fail site=reserved_texture hr=0x8007000e bytes=4194304 n=1
victory-mem t=6000 fallback what=levels_on_demand why=cut_no_tiles held_levels=1
victory-mem t=9000 tick frame=10 used_mb=7000 budget_mb=9858 filled_mb=1600 targets_mb=1400 blocks_mb=2752 \
blocks_free_mb=1100 tiles_mb=0 tile_heaps_free_mb=0 buffers_mb=900 windows_mb=40 other_mb=1960 ws_mb=3000 \
ws_peak_mb=3500 commit_mb=9000 commit_peak_mb=9500 rss_mb=n/d rss_peak_mb=n/d
victory-mem t=9000 counts fails=1 refused_room=3 tiled_made=0 tiled_no_cut=5 pipelines_made=2 pipelines_loaded=1500
victory-mem t=14000 tick frame=99 used_mb=9600 budget_mb=9858 filled_mb=2614 targets_mb=1409 blocks_mb=5056 \
blocks_free_mb=2400 tiles_mb=0 tile_heaps_free_mb=0 buffers_mb=900 windows_mb=263 other_mb=2014 ws_mb=3100 \
ws_peak_mb=3600 commit_mb=9100 commit_peak_mb=9700 rss_mb=n/d rss_peak_mb=n/d
victory-mem t=14000 counts fails=7 refused_room=5953 tiled_whole=2 tiled_no_reserved=0 tiled_made=0 tiled_no_cut=9 \
tiled_full_mb=0 held=0 held_mb=0 held_whole_mb=0 buffers_refused=31 buffers_refused_mb=400 buffers_capped=2 \
buffers_capped_mb=64 pipelines_made=3 pipelines_loaded=1638
"""

OLD = """\
2026-11-26T20:11:50.000000Z  INFO victory_loader::tls: static TLS redirected index=4
2026-11-26T20:11:52.000000Z  INFO victory_gpu::tiles: host copies of title textures take the card's memory level by \
level (VICTORY_LEVELS_ON_DEMAND=1) tier=4 on=true floor_kb=1024
2026-11-26T20:11:54.500000Z  INFO victory_gpu::pipeline::make: host pipelines all made made=0 loaded=1566 started_early=1
2026-11-26T20:11:57.000000Z  INFO victory_gpu::host: 30.0 fps, 33.3 ms/frame (0.1 preparing), 14 draws/frame, dropped 0
2026-11-26T20:12:10.000000Z  INFO victory_gpu::host: 20.0 fps, 50.0 ms/frame (0.1 preparing), 1402 draws/frame, dropped 0
2026-11-26T20:12:11.000000Z  INFO victory_gpu::copystat: memory: 2348 MB private (3660 MB of it in memory; the PC has 1 MB free
2026-11-26T20:12:12.000000Z  INFO victory_gpu::copystat: memory of textures: 1 title textures have no host copy yet (1 MB of \
title memory); host copies the host renders to or writes: 725 alive 1409 MB; host copies the title fills: 6460 alive 2614 MB \
(6394 of them placed), 17149 let go 6619 MB and 558 made again 526 MB since the start; 24483 host copies made in all; passes \
that made none for lack of room: 5953; the card: 9582 MB in use of a budget of 9858 MB, 4617 MB of the PC's memory shared
2026-11-26T20:12:12.000000Z  INFO victory_gpu::copystat: memory in blocks (VICTORY_TEXTURE_POOL=0 turns them off): 5056 MB of \
textures, 512 MB of their staging buffers
2026-11-26T20:12:13.000000Z  INFO victory_gpu::host: host copies in the card's memory: 3485 copies 1202 MB, their bytes
103061.447:0120:01ac:err:vkd3d-proton:vkd3d_try_allocate_device_memory: Failed to allocate 16777216 bytes on memory type 4.
2026-11-26T20:12:14.000000Z  WARN victory_gpu::host: no upload buffer error=0x8007000E size=4096
"""


def read(text):
    with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
        f.write(text.replace("\\\n", ""))
    return mem.read(Path(f.name))


class NewLines(unittest.TestCase):
    def test_the_tick_with_the_most_use_gives_the_card_and_the_balance(self):
        r = read(NEW)
        self.assertEqual(r["card"], "9600 / 9858 (97%)")
        self.assertEqual(r["blocks"], "5056 (2400 free)")
        self.assertEqual(r["other"], "2014")
        self.assertEqual(r["refused_room"], "5953")

    def test_failures_switches_and_phases(self):
        r = read(NEW)
        self.assertEqual(r["fails"], "7 (reserved_texture 1)")
        self.assertEqual(r["levels"], "asked 1, on 0, tier 4, held_only 1; fallback cut_no_tiles")
        self.assertEqual(r["switches"], "thin_on 1, rt_resolve_left_out 1, keep_freed 0, card_buffers 1, "
                         "buffers_room_kept 1, untrimmed VICTORY_RT_RESOLVE")
        self.assertEqual(r["phase device"], "0.9")
        self.assertEqual(r["phase pipeline_library"], "1.5")
        self.assertEqual(r["phase first_frame"], "n/d")
        self.assertEqual(r["process peak"], "ws 3600, commit 9700, rss n/d")
        self.assertEqual(r["pipelines"], "made 3, loaded 1638")
        self.assertEqual(r["tiled"], "made 0 whole 2 no_reserved 0 no_cut 9, all levels 0 MB")
        self.assertEqual(r["buffers refused"], "room 31 (400 MB), most 2 (64 MB)")
        self.assertEqual(r["held"], "0 (0 MB, 0 MB whole)")


class OldLines(unittest.TestCase):
    def test_an_old_log_gives_what_it_has(self):
        r = read(OLD)
        self.assertEqual(r["card"], "9582 / 9858 (97%)")
        self.assertEqual(r["filled"], "2614")
        self.assertEqual(r["targets"], "1409")
        self.assertEqual(r["blocks"], "5056 (n/d free)")
        self.assertEqual(r["buffers+windows"], "1202")
        self.assertEqual(r["refused_room"], "5953")
        self.assertEqual(r["vkd3d alloc failed"], "1")
        self.assertEqual(r["fails"], "n/d (layer warnings 1)")
        self.assertEqual(r["process peak"], "ws 3660, commit 2348, rss n/d")
        self.assertEqual(r["pipelines"], "made 0, loaded 1566")
        self.assertEqual(r["phase pipelines_made"], "4.5")
        self.assertEqual(r["phase first_frame"], "7.0")
        self.assertEqual(r["phase draws_500"], "20.0")
        self.assertEqual(r["phase device"], "n/d")
        self.assertEqual(r["levels"], "tier 4, on true")
        self.assertEqual(r["tiled"], "n/d (status lines 0)")

    def test_the_table_has_a_column_a_log(self):
        out = io.StringIO()
        mem.table({"a": read(OLD), "b": read(NEW)}, out)
        lines = out.getvalue().splitlines()
        self.assertTrue(lines[0].startswith("| | a | b |"))
        self.assertIn("| card used / budget MB | 9582 / 9858 (97%) | 9600 / 9858 (97%) |", lines)


if __name__ == "__main__":
    unittest.main()
