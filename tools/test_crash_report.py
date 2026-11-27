"""Tests of tools/crash-report.py: python3 -I tools/test_crash_report.py
Every file here is made up: no tester's data, no real folder."""
import importlib.util
import re
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

# No __pycache__ beside the tools: the repository's asset policy refuses binary files.
sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("crash_report", HERE / "crash-report.py")
crash = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(crash)

RUN = "\ufeff" + """started=2026-11-26 21:30:00
mode=debug
layer=<layer>\\target\\release\\victory.exe
layer_bytes=31457280
layer_date=2026-11-26 20:00:00
commit=4dbc0df
command="<layer>\\target\\release\\victory.exe" run "<game>\\game.exe" --console series-s --execute
pid=4242
ended=2026-11-26 21:45:00
seconds=900
exit=-1073741819
exit_hex=0xC0000005
"""
ENV = """VICTORY_THIN="1"
VICTORY_RT_RESOLVE="0 "
VICTORY_LEVELS_ON_DEMAND="1"
VICTORY_CACHE_DIR="%LOCALAPPDATA%\\VIctory\\cache-pareto"
VICTORY_CARD_BUFFERS_MB="4075"
VICTORY_PANEL="1"
before VICTORY_RT_RESOLVE="0 "
"""
WINDOWS = "# made up\nVICTORY_THIN=1\nVICTORY_RT_RESOLVE=0\nVICTORY_LEVELS_ON_DEMAND=1\n"
LINUX = "VICTORY_THIN=0\nVICTORY_KEEP_FREED=0\nVICTORY_CARD_BUFFERS_MB=2048\n"
PC = """windows=Example Windows 11 Pro 24H2 build 26100.1, 64-bit
processor=Example CPU, 8 cores, 16 threads
card=Example GPU 12GB, 12227 MB, driver 32.0.15.1 of 2026-10-01, 2560x1440 144 Hz, status OK
rebar=Example GPU 12GB: largest memory window 16384 MB
"""
E = "\x1b"
LOG = "\r\n".join([
    f"{E}[2m2026-11-26T21:30:01.000000Z{E}[0m {E}[32m INFO{E}[0m victory_gpu::host: host D3D12 device ready",
    "victory-mem t=5000 env thin_asked=1 rt_resolve_left_out=0 keep_freed=1 levels_asked=1 card_buffers=1 "
    "buffers_room_kept=1 untrimmed=VICTORY_RT_RESOLVE",
    "victory-mem t=9000 switches thin_asked=1 thin_on=1 rt_resolve_left_out=0 keep_freed=1 levels_asked=1 "
    "levels_on=1 tier=4 card_buffers=1 buffers_room_kept=1 untrimmed=VICTORY_RT_RESOLVE",
    "victory-mem t=9000 tick frame=10 used_mb=9700 budget_mb=9858",
] + ["2026-11-26T21:31:00.000000Z  WARN victory_gpu::host: no upload buffer error=0x8007000E size=4096"] * 3 + [
    "victory-mem t=14000 tick frame=99 used_mb=9600 budget_mb=9858",
    "2026-11-26T21:44:59.000000Z ERROR victory_gpu::host: the last thing before the end",
    "2026-11-26T21:44:59.500000Z  INFO victory_gpu::host: 20.0 fps, 50.0 ms/frame, 1402 draws/frame",
]) + "\r\n"
CRASH = "\n".join(
    ["victory-crash kind=exception pid=4242 thread=7 t_ms=1500 code=0xc0000005 at=victory.exe+0x1a2b3c",
     "", "== what ==", "access violation 0xc0000005 reading 0x0000000000000010",
     "", "== where ==", "victory.exe+0x1a2b3c (rip 0x7ff600001000)",
     "", "== registers ==", "rip=0x00007ff600001000 rsp=0x000000a0000ff000",
     "", "== stack =="] + [f"#{i} victory.exe+0x{i:x}" for i in range(20)] +
    ["", "== calls =="] + [f"call {i} ExecuteCommandLists" for i in range(1, 41)] +
    ["", "== card ==", "Example GPU 12GB, driver 32.0.15.1", "", "== extra ==", "something new",
     "", "== title =="] + [f"title says {i}" for i in range(12)] +
    ["victory-crash kind=watchdog pid=4242 thread=9 t_ms=1600", "", "== what ==", "the guard ended the run",
     "", "== stack ==", "#0 elsewhere"]) + "\n"


def session(folder, **files):
    """A session folder of `files` (run=..., crash_4242_txt=...: the name with . and - as _)."""
    folder.mkdir(parents=True, exist_ok=True)
    for key, text in files.items():
        name = key if "." in key else re.sub(r"_(txt|dmp)$", r".\1", key).replace("_", "-")
        data = text if isinstance(text, bytes) else text.encode("utf-8")
        (folder / (name if "." in name else name + ".txt")).write_bytes(data)
    return folder


def crashed(folder):
    return session(folder, run=RUN, env=ENV, pc=PC, log=LOG, crash_4242_txt=CRASH, crash_4242_dmp=b"MDMP" * 256,
                   **{"recipe-windows.env.txt": WINDOWS, "recipe-linux.env.txt": LINUX})


def report(path):
    return "\n".join(crash.summary(p) for p in crash.load(path))


class Crash(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.text = report(crashed(self.dir / "20261126-213000"))

    def test_outcome_where_and_stack(self):
        self.assertIn("outcome:  crash: exception pid=4242 thread=7 t_ms=1500 code=0xc0000005 at=victory.exe+0x1a2b3c "
                      "(crash-4242.txt)", self.text)
        self.assertIn("where:    victory.exe+0x1a2b3c (rip 0x7ff600001000)", self.text)
        self.assertIn("access violation 0xc0000005 reading", self.text)
        self.assertIn("#0 victory.exe+0x0", self.text)
        self.assertIn("4 more", self.text)

    def test_the_reports_after_the_first_and_the_titles_last_words(self):
        self.assertIn("also:     watchdog pid=4242 thread=9 t_ms=1600 (crash-4242.txt)", self.text)
        self.assertIn("the guard ended the run", self.text)
        self.assertNotIn("#0 elsewhere", self.text)
        self.assertIn("title says 11", self.text)
        self.assertNotIn("title says 3", self.text)

    def test_the_last_30_calls(self):
        self.assertIn("call 40 ExecuteCommandLists", self.text)
        self.assertIn("call 11 ExecuteCommandLists", self.text)
        self.assertNotIn("call 10 ExecuteCommandLists", self.text)
        self.assertIn("the last 30 of 40", self.text)

    def test_switches_not_as_the_recipe_and_as_taken(self):
        self.assertIn('VICTORY_RT_RESOLVE="0 " (recipe "0"; set before start.cmd)', self.text)
        self.assertIn('VICTORY_KEEP_FREED not set (recipe "0")', self.text)
        self.assertIn('VICTORY_PANEL="1" (not in the recipe)', self.text)
        self.assertNotIn('VICTORY_THIN="1"', self.text)
        self.assertIn('start.cmd set: VICTORY_CARD_BUFFERS_MB="4075"', self.text)
        self.assertIn("rt_resolve_left_out 0, the recipe gives 1", self.text)
        self.assertIn("untrimmed VICTORY_RT_RESOLVE", self.text)

    def test_card_memory_log_and_files(self):
        self.assertIn("Example GPU 12GB, 12227 MB, driver 32.0.15.1", self.text)
        self.assertIn("largest memory window 16384 MB", self.text)
        self.assertIn("last tick (t=14.0 s) 9600 / 9858 MB (97%), most 9700 / 9858 MB (98%)", self.text)
        self.assertIn("3 WARN, 1 ERROR", self.text)
        self.assertIn("(x3) WARN victory_gpu::host: no upload buffer", self.text)
        self.assertIn("ERROR victory_gpu::host: the last thing before the end", self.text)
        self.assertIn("crash-4242.dmp (1 KB, not read)", self.text)
        self.assertIn("registers (1 line), extra (1 line)", self.text)
        self.assertIn("exit -1073741819 (0xC0000005: access violation)", self.text)
        self.assertIn("missing: out.txt", self.text)
        self.assertNotIn(E, self.text)


class Packages(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())

    def test_a_zip_with_backslashes_in_its_names(self):
        src = crashed(self.dir / "s")
        z = self.dir / "VIctory-20261126-213000.zip"
        with zipfile.ZipFile(z, "w") as f:
            for p in src.iterdir():
                f.write(p, "20261126-213000\\" + p.name)
        text = report(z)
        self.assertIn("crash: exception pid=4242", text)
        self.assertIn("call 40 ExecuteCommandLists", text)

    def test_a_folder_of_sessions_gives_one_summary_each(self):
        crashed(self.dir / "logs" / "20261126-213000")
        session(self.dir / "logs" / "20261126-220000", run="started=x\nended=y\nexit=0\nexit_hex=0x00000000\n")
        (self.dir / "logs" / "tune-2048.txt").write_text("not a session")
        packs = crash.load(self.dir / "logs")
        self.assertEqual(len(packs), 2)
        self.assertIn("outcome:  ok", crash.summary(packs[1]))

    def test_only_a_log(self):
        text = report(session(self.dir / "p", log=LOG))
        self.assertIn("outcome:  unknown: no run.txt", text)
        self.assertIn("last tick (t=14.0 s) 9600 / 9858 MB", text)
        self.assertIn("missing: run.txt, pc.txt, env.txt", text)

    def test_a_crash_file_without_its_first_line_or_sections(self):
        text = report(session(self.dir / "p", crash_9_txt="== stack ==\n#0 somewhere\n", hang_9_1_txt="cut short"))
        self.assertIn("crash: (no first line) (crash-9.txt)", text)
        self.assertIn("#0 somewhere", text)
        self.assertIn("hang-9-1.txt", text)


class Outcomes(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())

    def outcome(self, folder="p", **files):
        text = report(session(self.dir / folder, **files))
        return re.search(r"^outcome:  (.*)$", text, re.M)[1]

    def test_card_lost(self):
        lost = "victory-crash kind=device-removed pid=5 thread=1 t_ms=9\n\n== what ==\nhung\n\n== context ==\ntrail 1\n"
        self.assertTrue(self.outcome(crash_5_txt=lost).startswith("card lost: device-removed pid=5"))
        self.assertIn("context:  trail 1", report(self.dir / "p"))
        self.assertEqual(self.outcome("q", run="ended=x\nexit=-2005270523\nexit_hex=0x887A0005\n"),
                         "card lost: exit -2005270523 (0x887A0005: device removed)")

    def test_an_exception_without_code_nor_place(self):
        got = self.outcome(crash_6_txt="victory-crash kind=exception pid=6 thread=2 t_ms=4\n\n== stack ==\n#0 x\n")
        self.assertEqual(got, "crash: exception pid=6 thread=2 t_ms=4 (crash-6.txt)")

    def test_hang_then_an_end_by_itself(self):
        hang = "victory-crash kind=hang seconds=10\n== threads ==\nmain waits\n"
        got = self.outcome(hang_5_1_txt=hang, hang_5_2_txt=hang, run="ended=x\nexit=0\nexit_hex=0x00000000\n")
        self.assertEqual(got, "hang: hang seconds=10 (hang-5-1.txt); 2 reports; then exit 0")

    def test_exits(self):
        self.assertEqual(self.outcome(run="ended=x\nexit=101\nexit_hex=0x00000065\n"), "exit 101 (0x00000065: a Rust panic)")
        self.assertEqual(self.outcome(run="started=x\n"),
                         "unknown: run.txt has no end (the window was closed, or the PC stopped, before the title ended)")
        self.assertEqual(self.outcome(run="ended=x\nexit=-1073741510\nexit_hex=0xC000013A\n"),
                         "stopped: exit -1073741510 (0xC000013A: Ctrl+C, or its window closed)")

    def test_the_log_tells_what_no_file_says(self):
        log = "2026-11-26T21:44:59.000000Z ERROR victory_gpu::host: device removed: 0x887A0005\n"
        got = self.outcome(run="ended=x\nexit=1\nexit_hex=0x00000001\n", log=log)
        self.assertEqual(got, "exit 1 (0x00000001); the log says: card lost")


def calls(thread, n, newest, mark=""):
    """A thread's block of the calls section as the layer writes it (newest last)."""
    head = f"thread {thread}{mark}: {n} of its last {n} calls, newest last"
    lines = [f"  {float(n - i):>10.1f} ms ago  submit lists={i} parts=1 late=0" for i in range(1, n)]
    return [head] + lines + [f"  {0.5:>10.1f} ms ago  {newest}"]


# As crates/victory-loader/src/crashlog (windows-xtx-fox-debugger e5a0506) writes them.
WATCHDOG = "\n".join(
    ["victory-crash kind=watchdog pid=7 thread=3 t_ms=99000", "", "== what ==",
     "the title ended itself: abort, code 0x3", "", "== stack ==", "#0 victory.exe+0x10", "", "== calls =="]
    + calls(3, 40, "title_exit code=0x3", " (the one reported)") + calls(9, 8, "present frame=7 planes=1")
    + ["(51 threads have notes; 0 times a thread found no ring)", "", "== card ==", "Example GPU", "",
       "== title ==", "  title said: bye", "", "== threads ==", "12 threads besides the one reporting",
       'thread 9 "render" start victory.exe+0x20 priority 0 (base 8)', "  #0  victory.exe+0x21"]) + "\n"
HANG = "\n".join(
    ["victory-crash kind=hang pid=5 thread=2 t_ms=30000 n=1", "", "== what ==",
     "no frame for 20 s (VICTORY_HANG_SECONDS=20); the last was frame 900; the run goes on", "",
     "== threads ==", "3 threads besides the one reporting", 'thread 11 "main" start game.exe+0x1 priority 0 (base 8)',
     "  #0  ntdll.dll+0x9", "", "== calls =="]
    + calls(2, 1, "present frame=1 planes=1", " (the one reported)")[:1]
    + calls(11, 12, "kernel32.dll!WaitForSingleObject rcx=0x1f4 rdx=0xffffffff r8=0x0")
    + ["", "== card ==", "Example GPU", "", "== title =="]) + "\n"


class LayerFormat(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())

    def test_a_watchdog_is_the_title_ending_itself_not_a_hang(self):
        text = report(session(self.dir / "w", crash_7_txt=WATCHDOG, run="ended=x\nexit=3\nexit_hex=0x00000003\n"))
        self.assertIn("outcome:  title ended itself: watchdog pid=7 thread=3 t_ms=99000 (crash-7.txt)", text)
        self.assertIn("the title ended itself: abort, code 0x3", text)

    def test_the_calls_shown_are_the_reported_threads_newest(self):
        text = report(session(self.dir / "w", crash_7_txt=WATCHDOG))
        self.assertIn("thread 3 (the one reported): 40 of its last 40 calls, newest last; the last 30:", text)
        self.assertIn("title_exit code=0x3", text)
        self.assertIn("submit lists=11 parts=1", text)
        self.assertNotIn("submit lists=10 parts=1", text)
        self.assertNotIn("present frame=7", text)
        self.assertIn("others:   thread 9 (8 calls)", text)
        self.assertIn("(51 threads have notes", text)
        self.assertIn("threads:  12 threads besides the one reporting", text)

    def test_a_hang_alone_then_exit_0_is_a_hang_with_the_threads_and_the_calls_that_matter(self):
        text = report(session(self.dir / "h", hang_5_1_txt=HANG, run="ended=x\nexit=0\nexit_hex=0x00000000\n"))
        self.assertIn("outcome:  hang: hang pid=5 thread=2 t_ms=30000 n=1 (hang-5-1.txt); then exit 0", text)
        self.assertIn("the run goes on", text)
        self.assertIn('thread 11 "main" start game.exe+0x1', text)
        self.assertIn("kernel32.dll!WaitForSingleObject rcx=0x1f4", text)
        self.assertNotIn("crash", re.search(r"^outcome:.*$", text, re.M)[0].replace("crash-", ""))

    def test_a_zip_as_compress_archive_makes_it_files_at_its_root(self):
        z = self.dir / "VIctory-20261126-213000.zip"
        with zipfile.ZipFile(z, "w") as f:
            f.writestr("run.txt", RUN)
            f.writestr("crash-7.txt", WATCHDOG)
        text = report(z)
        self.assertIn("== VIctory-20261126-213000.zip\n", text)
        self.assertIn("title ended itself: watchdog pid=7", text)


class Scripts(unittest.TestCase):
    def test_every_key_read_is_written_by_the_scripts(self):
        scripts = "\n".join(p.read_text(encoding="utf-8-sig") for p in (HERE.parent / "scripts").glob("*.ps1"))
        for key in crash.RUN_KEYS + crash.PC_KEYS:
            self.assertIn(f"{key}=", scripts, key)
        for name in crash.package.FILES:
            self.assertIn(name, scripts, name)


if __name__ == "__main__":
    unittest.main()
