#!/usr/bin/env python3
"""The card's and the process's memory from layer logs, one column a log.
usage: python3 -I tools/mem-report.py <log> [<log> ...]   (start.cmd /debug: its debug-*.txt)
Reads the VICTORY_MEM_DEBUG lines ("victory-mem t=<ms> <kind> k=v ...") or, without
them, what diagnostics builds write at info; what a log lacks is n/d. Phases: seconds
from the process's start (VICTORY_MEM_DEBUG) or the log's first timestamp (older logs).
"""
import re
import sys
from datetime import datetime
from pathlib import Path

ANSI = re.compile(r"\x1b\[[0-9;]*m")
TS = re.compile(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z")
MEM = re.compile(r"victory-mem t=(\d+) (\w+) ?(.*)")
CARD = re.compile(r"the card: (\d+) MB in use of a budget of (\d+) MB")
FILLED = re.compile(r"host copies the title fills: \d+ alive (\d+) MB")
TARGETS = re.compile(r"host copies the host renders to or writes: \d+ alive (\d+) MB")
ROOM = re.compile(r"passes that made none for lack of room: (\d+)")
BLOCKS = re.compile(r"memory in blocks .*?: (\d+) MB of textures")
COPIES = re.compile(r"host copies in the card's memory: \d+ copies (\d+) MB")
PRIVATE = re.compile(r"memory: (\d+) MB private \((\d+) MB of it in memory")
MADE = re.compile(r"host pipelines all made made=(\d+) loaded=(\d+)")
LEVELS = re.compile(r"level by level .*?tier=(-?\d+) on=(\w+)")
FPS = re.compile(r" fps, [\d.]+ ms/frame .*?, (\d+) draws/frame")
WARNS = ("no host texture", "no upload buffer", "no shared buffer", "no unordered-access buffer", "no block of texture memory",
         "no read-back buffer", "no buffer in card memory the CPU maps", "no heap for texture levels")
PHASES = ("device", "shader_cache", "pipeline_library", "pipelines_made", "first_frame", "draws_500")
ROWS = [("card used / budget MB", "card"), ("filled textures MB", "filled"), ("other host textures MB", "targets"),
        ("texture blocks MB", "blocks"), ("tiles MB", "tiles"), ("buffer copies MB", "buffers"),
        ("windows MB", "windows"), ("buffers+windows MB", "buffers+windows"), ("not accounted MB", "other"),
        ("creations failed", "fails"), ("vkd3d alloc failed", "vkd3d alloc failed"),
        ("textures refused for room", "refused_room"), ("switches as taken", "switches"),
        ("levels on demand", "levels"), ("level by level", "tiled"),
        ("windows on the card", "windows taken"), ("buffer copies refused", "buffers refused"),
        ("copies of the levels viewed", "held"),
        ("process peak MB", "process peak"), ("pipelines", "pipelines")] + [
        (f"phase {p} s", f"phase {p}") for p in PHASES]


def fields(text):
    """The k=v fields of a victory-mem line."""
    return dict(f.split("=", 1) for f in text.split() if "=" in f)


def num(value):
    return int(float(value)) if re.fullmatch(r"-?[\d.]+", str(value or "")) else None


class Log:
    """What one log says; `old` holds the last value of each older line."""

    def __init__(self):
        self.ticks, self.counts, self.sites, self.phases, self.old, self.oldphase = [], [], {}, {}, {}, {}
        self.switches, self.fallback, self.vkd3d, self.warns, self.t0 = None, None, 0, 0, None

    def new(self, t, kind, f):
        if kind in ("tick", "counts"):
            (self.ticks if kind == "tick" else self.counts).append(f)
        elif kind == "fail":
            self.sites[f.get("site", "?")] = max(self.sites.get(f.get("site", "?"), 0), num(f.get("n")) or 0)
        elif kind == "phase":
            self.phases.setdefault(f.get("name"), t / 1000)
        elif kind in ("env", "switches"):  # env: at the start; switches: at the first tick, wins
            self.switches = {**(self.switches or {}), **f}
        elif kind == "fallback":
            self.fallback = f.get("why")

    def older(self, line, seconds):
        for key, rx in (("card", CARD), ("filled", FILLED), ("targets", TARGETS), ("room", ROOM),
                        ("blocks", BLOCKS), ("copies", COPIES), ("made", MADE)):
            m = rx.search(line)
            if m:
                self.old[key] = m.groups()
        m = CARD.search(line)
        if m and int(m[1]) >= int(self.old.get("card_max", ("0", "0"))[0]):
            self.old["card_max"] = m.groups()
        m = PRIVATE.search(line)
        if m:
            peak = self.old.get("private", (0, 0))
            self.old["private"] = (max(peak[0], int(m[1])), max(peak[1], int(m[2])))
        m = FPS.search(line)
        if m:
            self.oldphase.setdefault("first_frame", seconds)
            if int(m[1]) >= 500:
                self.oldphase.setdefault("draws_500", seconds)
        if MADE.search(line):
            self.oldphase.setdefault("pipelines_made", seconds)
        m = LEVELS.search(line)
        if m:
            self.old["levels"] = m.groups()
        if "textures with levels on demand:" in line:
            self.old["tiled"] = self.old.get("tiled", 0) + 1
        if "host pipeline library loaded" in line:
            self.oldphase.setdefault("pipeline_library", seconds)


def read(path):
    """The rows of `path`, by key."""
    log = Log()
    with open(path, errors="replace") as f:
        for raw in f:
            line = ANSI.sub("", raw)
            m = MEM.search(line)
            if m:
                log.new(int(m[1]), m[2], fields(m[3]))
                continue
            if "vkd3d_try_allocate_device_memory: Failed" in line:
                log.vkd3d += 1
            if any(w in line for w in WARNS) and " WARN " in line:
                log.warns += 1
            ts = TS.match(line)
            if ts:
                t = datetime.fromisoformat(ts[1])
                log.t0 = log.t0 or t
                log.older(line, (t - log.t0).total_seconds())
    return rows(log)


def pct(used, budget):
    return f"{used} / {budget} ({round(100 * used / budget)}%)" if budget else "n/d"


def new_rows(log, r, nd="n/d"):
    """`r` from the VICTORY_MEM_DEBUG lines: the card at the tick of its most use, counters at the last."""
    top = max(log.ticks, key=lambda f: num(f.get("used_mb")) or 0)
    c = log.counts[-1] if log.counts else log.ticks[-1]
    g = lambda k, f=top: f.get(k, nd)
    r["card"] = pct(num(g("used_mb")) or 0, num(g("budget_mb")) or 0)
    for key in ("filled", "targets", "tiles", "buffers", "windows", "other"):
        r[key] = g(f"{key}_mb")
    r["blocks"] = f"{g('blocks_mb')} ({g('blocks_free_mb')} free)"
    r["buffers+windows"] = str((num(g("buffers_mb")) or 0) + (num(g("windows_mb")) or 0))
    sites = ", ".join(f"{s} {n}" for s, n in sorted(log.sites.items()))
    r["fails"] = g("fails", c) + (f" ({sites})" if sites else "")
    r["refused_room"] = g("refused_room", c)
    r["tiled"] = " ".join(f"{k} {g('tiled_' + k, c)}" for k in ("made", "whole", "no_reserved", "no_cut")) + \
        f", all levels {g('tiled_full_mb', c)} MB"
    r["windows taken"] = f"{g('windows_taken', c)} ({g('windows_taken_mb', c)} MB), refused: " + \
        f"card full {g('windows_card_full', c)}, most {g('windows_most', c)}"
    r["buffers refused"] = f"room {g('buffers_refused', c)} ({g('buffers_refused_mb', c)} MB), " + \
        f"most {g('buffers_capped', c)} ({g('buffers_capped_mb', c)} MB)"
    r["held"] = f"{g('held', c)} ({g('held_mb', c)} MB, {g('held_whole_mb', c)} MB whole)"
    peak = lambda k: max((f.get(k, nd) for f in log.ticks), key=lambda v: num(v) or -1)
    r["process peak"] = f"ws {peak('ws_peak_mb')}, commit {peak('commit_peak_mb')}, rss {peak('rss_peak_mb')}"
    r["pipelines"] = f"made {g('pipelines_made', c)}, loaded {g('pipelines_loaded', c)}"


def old_rows(log, r):
    """`r` from the lines diagnostics builds write at info."""
    o = log.old
    if "card_max" in o:
        r["card"] = pct(int(o["card_max"][0]), int(o["card_max"][1]))
    for key, src in (("filled", "filled"), ("targets", "targets"), ("buffers+windows", "copies"), ("refused_room", "room")):
        if src in o:
            r[key] = o[src][0]
    if "blocks" in o:
        r["blocks"] = f"{o['blocks'][0]} (n/d free)"
    r["fails"] = f"n/d (layer warnings {log.warns})"
    if "private" in o:
        r["process peak"] = f"ws {o['private'][1]}, commit {o['private'][0]}, rss n/d"
    if "levels" in o:
        r["levels"] = f"tier {o['levels'][0]}, on {o['levels'][1]}"
        r["tiled"] = f"n/d (status lines {o.get('tiled', 0)})"
    if "made" in o:
        r["pipelines"] = f"made {o['made'][0]}, loaded {o['made'][1]}"


def rows(log, nd="n/d"):
    r = {k: nd for _, k in ROWS}
    r["vkd3d alloc failed"] = str(log.vkd3d)
    (new_rows if log.ticks else old_rows)(log, r)
    if log.switches:
        s = log.switches
        r["levels"] = f"asked {s.get('levels_asked', nd)}, on {s.get('levels_on', nd)}, tier {s.get('tier', nd)}, " \
            f"held_only {s.get('held_only', nd)}" + (f"; fallback {log.fallback}" if log.fallback else "")
        r["switches"] = ", ".join(f"{k} {s.get(k, nd)}" for k in ("thin_on", "rt_resolve_left_out", "keep_freed",
                                                                  "card_buffers", "buffers_room_kept", "untrimmed"))
    for p in PHASES:
        v = log.phases.get(p, log.oldphase.get(p) if not log.phases else None)
        r[f"phase {p}"] = nd if v is None else f"{v:.1f}"
    return r


def table(logs, out):
    """`logs`: name to rows; a Markdown table, a column a log."""
    names = list(logs)
    out.write("| | " + " | ".join(names) + " |\n|---|" + "---|" * len(names) + "\n")
    for label, key in ROWS:
        out.write(f"| {label} | " + " | ".join(logs[n][key] for n in names) + " |\n")


def main(argv):
    if not argv:
        sys.exit(__doc__)
    table({Path(a).stem: read(Path(a)) for a in argv}, sys.stdout)


if __name__ == "__main__":
    main(sys.argv[1:])
