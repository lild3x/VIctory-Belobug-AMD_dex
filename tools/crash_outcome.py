"""How a run ended, for tools/crash-report.py: from the layer's crash and hang files, run.txt's
exit code, and what log.txt says (its victory-mem lines, WARN and ERROR lines, its end)."""
import collections
import re


# (watchdog: the title ended itself, by an abort, a terminate or an exit code of its own; a hang
# report, hang-<pid>-<n>.txt, is written while the run goes on.)
KINDS = {"exception": "crash", "panic": "crash", "device-removed": "card lost", "hang": "hang",
         "watchdog": "title ended itself"}
EXITS = {0xC0000005: "access violation", 0xC0000409: "fail fast: a Rust abort or a stack buffer overrun",
         0xC00000FD: "stack overflow", 0xC0000374: "heap corruption", 0xC000001D: "illegal instruction",
         0xC0000017: "no memory", 0xC0000135: "a DLL was not found", 0xC0000142: "a DLL failed to start",
         0xC000013A: "Ctrl+C, or its window closed", 0x887A0005: "device removed", 101: "a Rust panic"}
CTRL_C = "-1073741510"
LOST = 0x887A0005
LEVEL = re.compile(r"^\S+\s+(TRACE|DEBUG|INFO|WARN|ERROR)\s+(.*)$")
HINTS = (("card lost", re.compile(r"device.?removed|0x887A000[5-7]", re.I)), ("panic", re.compile("panicked at")))


def exit_text(run):
    """run.txt's exit code, with its hexadecimal form and name."""
    code = run.get("exit", [""])[-1]
    if not re.fullmatch(r"-?\d+", code) or code == "0":
        return f"exit {code}"
    n = int(code) & 0xFFFFFFFF
    name = EXITS.get(n)
    return f"exit {code} (0x{n:08X}" + (f": {name})" if name else ")")


class Log:
    """One pass over log.txt (`mem`: tools/mem-report.py, whose victory-mem parsing is used)."""

    def __init__(self, text, mem):
        self.mem, self.last, self.top = mem, None, None
        self.taken, self.levels, self.hints = {}, collections.Counter(), []
        self.warns, self.tail = collections.deque(maxlen=15), collections.deque(maxlen=5)
        for raw in text.splitlines():
            self.line(mem.ANSI.sub("", raw).rstrip())

    def used(self, f):
        return self.mem.num(f.get("used_mb")) or 0

    def line(self, line):
        m = self.mem.MEM.search(line)
        if m:
            f = self.mem.fields(m[3])
            if m[2] == "tick":
                self.last = (int(m[1]), f)
                self.top = f if not self.top or self.used(f) >= self.used(self.top) else self.top
            elif m[2] in ("env", "switches"):
                self.taken[m[2]] = f
            return
        if not line:
            return
        self.tail.append(line)
        lv = LEVEL.match(line)
        if lv and lv[1] in ("WARN", "ERROR"):
            self.levels[lv[1]] += 1
            said = f"{lv[1]} {lv[2]}"
            if self.warns and self.warns[-1][0] == said:
                self.warns[-1][1] += 1
            else:
                self.warns.append([said, 1])
        self.hints += [h for h, rx in HINTS if h not in self.hints and rx.search(line)]


def reports(pkg, package):
    """The reports of the layer's crash files, then of its hang files, the cause first:
    (file name, first line's fields or None, sections)."""
    names = pkg.named(r"crash-.*\.txt$") + pkg.named(r"hang-.*\.txt$")
    return [(n, head, sections) for n in names for head, sections in package.crash(pkg.text(n))]


def described(name, head):
    """What a report is (crash, card lost, hang) and its first line, said."""
    if head is None:
        return KINDS["hang" if name.startswith("hang") else "exception"], f"(no first line) ({name})"
    said = " ".join([head.get("kind", "?")] + [f"{k}={v}" for k, v in head.items() if k != "kind"])
    return KINDS.get(head.get("kind"), "crash"), f"{said} ({name})"


def outcome(run, found, log):
    """The outcome line: the first report, else run.txt's end, and what the log says."""
    if found:
        word, said = described(*found[0][:2])
        if word != "hang":
            return f"{word}: {said}"
        more = f"; {len(found)} reports" if len(found) > 1 else ""
        return f"hang: {said}{more}" + (f"; then {exit_text(run)}" if "exit" in run else "")
    if not run:
        text = "unknown: no run.txt"
    elif "ended" not in run or "exit" not in run:
        text = "unknown: run.txt has no end (the window was closed, or the PC stopped, before the title ended)"
    elif run["exit"][-1] == "0":
        text = "ok"
    elif re.fullmatch(r"-?\d+", run["exit"][-1]) and int(run["exit"][-1]) & 0xFFFFFFFF == LOST:
        text = "card lost: " + exit_text(run)
    else:
        text = ("stopped: " if run["exit"][-1] == CTRL_C else "") + exit_text(run)
    return text + (f"; the log says: {', '.join(log.hints)}" if log.hints else "")
