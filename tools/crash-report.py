#!/usr/bin/env python3
"""What went wrong in a run of start.cmd, from what a tester sends back: a session folder
(%LOCALAPPDATA%\\VIctory\\logs\\<date>-<time>), the folder of them, or a zip of one or more.
usage: python3 -I tools/crash-report.py <folder or zip> [...]
Says how the run ended, where and the stack (the layer's crash-<pid>.txt), the last 30 calls,
the switches not as the recipe has them, the card, its memory at the last victory-mem tick, and
the log's last WARN and ERROR lines. Any file can be missing: what is not there is not said.
"""
import importlib.util
import re
import sys
from pathlib import Path

# No __pycache__ beside the tools: the repository's asset policy refuses binary files.
sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent


def sibling(name, file):
    spec = importlib.util.spec_from_file_location(name, HERE / file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


mem = sibling("mem_report", "mem-report.py")
package = sibling("crash_package", "crash_package.py")
judge = sibling("crash_outcome", "crash_outcome.py")
load = package.load

RUN_KEYS = ("started", "ended", "exit", "mode", "seconds", "layer", "layer_bytes", "layer_date", "commit", "closed")
PC_KEYS = ("card", "rebar")
# Set by start.cmd itself, not in the recipe nor the tester's doing; the first is said.
START_SHOWN = ("VICTORY_CARD_BUFFERS_MB",)
START_SET = START_SHOWN + ("VICTORY_CACHE_DIR", "VICTORY_CRASH_DIR", "VICTORY_LOG", "VICTORY_KEYS", "VICTORY_GAME_DIR",
                           "VICTORY_SKIP_PIPELINES", "VICTORY_MEM_DEBUG", "VICTORY_LOGS_KEEP", "VICTORY_LOGS_KEEP_CRASHES")
# What the layer makes of a variable (victory-mem env and switches lines), as its code reads it.
TAKEN = (("thin_asked", "VICTORY_THIN", lambda v: v == "1"),
         ("rt_resolve_left_out", "VICTORY_RT_RESOLVE", lambda v: v == "0"),
         ("keep_freed", "VICTORY_KEEP_FREED", lambda v: v != "0"),
         ("levels_asked", "VICTORY_LEVELS_ON_DEMAND", lambda v: v == "1"),
         ("card_buffers", "VICTORY_CARD_BUFFERS", lambda v: v != "0"),
         ("buffers_room_kept", "VICTORY_CARD_ROOM_FOR_BUFFERS", lambda v: v != "0"))
SAID = ("thin_asked", "thin_on", "rt_resolve_left_out", "keep_freed", "levels_asked", "levels_on", "card_buffers",
        "buffers_room_kept")
SHOWN = ("", "what", "where", "stack", "calls", "card", "threads", "title", "context")
PAD = " " * 10
CALL_THREAD = re.compile(r"^thread \d+")


def block(label, lines, most=None, last=False, below=False):
    """Non-empty `lines` after `label` (the first beside it, or all below it), `most` at most."""
    lines = [l for l in lines if l.strip()]
    shown = (lines[-most:] if last else lines[:most]) if most else lines
    if not shown:
        return []
    out = [label] + [PAD + l for l in shown] if below else [f"{label:<10}{shown[0]}"] + [PAD + l for l in shown[1:]]
    return out + ([f"{PAD}... {len(lines) - most} more"] if most and len(lines) > most and not last else [])


def call_blocks(lines):
    """The calls section by thread, as the layer writes it ("thread <id>...: ..., newest last", the
    reported thread first, then the others that called last): (header, calls) each, header None
    for calls before any; and the section's notes, "(...)"."""
    blocks, notes = [], []
    for line in (l for l in lines if l.strip()):
        if CALL_THREAD.match(line):
            blocks.append((line.strip(), []))
        elif line.startswith("("):
            notes.append(line.strip())
        elif blocks:
            blocks[-1][1].append(line)
        else:
            blocks.append((None, [line]))
    return blocks, notes


def calls_lines(lines, hang):
    """The reported thread's last 30 calls; with a hang, or when it has none, also those of the
    thread that called last (the one reporting a hang is the guard's, not the one stuck)."""
    blocks, notes = call_blocks(lines)
    shown = blocks[:1]
    if blocks and (hang or not blocks[0][1]):
        shown += [b for b in blocks[1:] if b[1]][:1]
    out = []
    for head, calls in shown:
        label = f"calls:    the last {min(30, len(calls))} of {len(calls)}:" if head is None else \
            f"calls:    {head}" + ("; the last 30:" if len(calls) > 30 else ":")
        out += block(label, calls, 30, last=True, below=True) if calls else [label.rstrip(":")]
    others = [f"{CALL_THREAD.match(h)[0]} ({len(c)} call{'' if len(c) == 1 else 's'})"
              for h, c in blocks if h and (h, c) not in shown]
    out += [f"{'others:':<10}{', '.join(others[:12])}" + (f" and {len(others) - 12} more" if len(others) > 12 else "")
            ] if others else []
    return out + [PAD + n for n in notes]


def crash_lines(found):
    if not found:
        return []
    name, head, sec = found[0]
    hang = judge.described(name, head)[0] == "hang"
    out = block("what:", sec.get("what", []), 3) + block("where:", sec.get("where", []), 4)
    out += block("stack:", sec.get("stack", []) or sec.get("", []), 16)
    threads = sec.get("threads", [])
    out += block("threads:", threads, 16) if hang else block("threads:", [l for l in threads if l.strip()][:1])
    out += block("context:", sec.get("context", []), 12) + block("title:", sec.get("title", []), 8, last=True)
    out += calls_lines(sec.get("calls", []), hang)
    counted = {k: len([l for l in v if l.strip()]) for k, v in sec.items() if k not in SHOWN}
    others = [f"{k} ({n} line{'' if n == 1 else 's'})" for k, n in counted.items()]
    out += [f"sections: {', '.join(others)} (in {name})"] if others else []
    for other, h, s in found[1:]:
        out += block("also:", [judge.described(other, h)[1]] + s.get("what", [])[:1])
    return out


def recipe_lines(pkg, now, before, rec):
    differ, ours = [], []
    for k in sorted(set(rec) | set(now)):
        v, r = now.get(k), rec.get(k)
        tag = "; set before start.cmd" if k in before else ""
        if k in START_SET and k not in before:
            ours += [f'{k}="{v}"'] if k in START_SHOWN and v is not None else []
        elif v is None and "env.txt" in pkg.files:
            differ.append(f'{k} not set (recipe "{r}")')
        elif v is not None and v != r:
            differ.append(f'{k}="{v}" (' + ("not in the recipe" if r is None else f'recipe "{r}"') + f"{tag})")
    return block("switches:", differ) + ([f"start.cmd set: {', '.join(ours)}"] if ours else [])


def switch_lines(pkg, log):
    now, before = package.env(pkg.text("env.txt"))
    rec = package.recipe(pkg, HERE.parent)
    out = recipe_lines(pkg, now, before, rec)
    seen = log.taken.get("switches") or log.taken.get("env")
    if seen:
        said = ", ".join(f"{k} {seen[k]}" for k in SAID if k in seen)
        loose = seen.get("untrimmed", "none")
        out.append(f"taken:    {said}" + (f"; untrimmed {loose}" if loose != "none" else ""))
        wrong = [f"{k} {seen[k]}, the recipe gives {int(rule(rec[v]))} ({v}={rec[v]})"
                 for k, v, rule in TAKEN if k in seen and v in rec and seen[k] != str(int(rule(rec[v])))]
        out += block("not as the recipe:", wrong, below=True)
    return out


def card_mb(f):
    used, budget = mem.num(f.get("used_mb")) or 0, mem.num(f.get("budget_mb")) or 0
    return f"{used} / {budget} MB" + (f" ({round(100 * used / budget)}%)" if budget else "")


def card_lines(pkg, found, log):
    pc = package.keys(pkg.text("pc.txt"))
    out = block("card:", pc.get("card", []) + pc.get("rebar", []))
    out += block("layer's:", found[0][2].get("card", []), 4) if found else []
    if log.last:
        out.append(f"memory:   last tick (t={log.last[0] / 1000:.1f} s) {card_mb(log.last[1])}, most {card_mb(log.top)}")
    return out


def size(n):
    return f"{n / 2**20:.1f} MB" if n >= 2**20 else f"{round(n / 1024)} KB"


def file_lines(pkg):
    dumps = [f"{n} ({size(pkg.size(n))}, not read)" for n in pkg.named(r".*\.dmp$")]
    missing = [n for n in package.FILES if n not in pkg.files]
    return block("files:", dumps + ([f"missing: {', '.join(missing)}"] if missing else []))


def run_lines(run):
    if not run:
        return []
    g = lambda k: run.get(k, ["?"])[-1]
    return [f"run:      mode {g('mode')}, {g('seconds')} s, {judge.exit_text(run)}; layer {g('layer')} "
            f"({g('layer_bytes')} bytes of {g('layer_date')}, commit {g('commit')})"] + block("closed:", run.get("closed", []))


def summary(pkg):
    """The summary of one package, as text."""
    run, found = package.keys(pkg.text("run.txt")), judge.reports(pkg, package)
    log = judge.Log(pkg.text("log.txt"), mem)
    out = [f"== {pkg.name}", f"outcome:  {judge.outcome(run, found, log)}"] + run_lines(run)
    out += crash_lines(found) + switch_lines(pkg, log) + card_lines(pkg, found, log)
    if log.levels or log.warns:
        out += block(f"log:      {log.levels['WARN']} WARN, {log.levels['ERROR']} ERROR; the last {len(log.warns)}:",
                     [f"(x{n}) {s}" if n > 1 else s for s, n in log.warns], below=True)
    out += block("log end:", list(log.tail)) + file_lines(pkg)
    return "\n".join(out) + "\n"


def main(argv):
    if not argv:
        sys.exit(__doc__)
    for arg in argv:
        for pkg in load(arg):
            sys.stdout.write(summary(pkg) + "\n")


if __name__ == "__main__":
    main(sys.argv[1:])
