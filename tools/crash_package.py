"""What start.cmd leaves for a run, read for tools/crash-report.py: a session folder, a folder of
them (%LOCALAPPDATA%\\VIctory\\logs) or a zip of one or more, whatever is missing from them.
The files are scripts\\session.ps1's (run.txt, pc.txt, env.txt, log.txt, out.txt, the recipe's
copies) and the layer's (crash-<pid>.txt and .dmp, hang-<pid>-<n>.txt; VICTORY_CRASH_DIR).
"""
import re
import zipfile
from pathlib import Path

FILES = ("run.txt", "pc.txt", "env.txt", "log.txt", "out.txt")
KNOWN = re.compile(r"^(run|pc|env|log|out)\.txt$|^(crash|hang)-[\w-]+\.(txt|dmp)$|^recipe-\w+\.env\.txt$", re.I)
FIELD = re.compile(r'([A-Za-z_][\w.-]*)=("[^"]*"|\S*)')
SECTION = re.compile(r"^==\s*(.+?)\s*==\s*$")
ENV = re.compile(r'^(before )?([A-Za-z_]\w*)="(.*)"\s*$')


def decode(data):
    """Text as PowerShell 5.1 (a BOM, or UTF-16), cmd or the layer write it, with LF ends."""
    if data[:2] in (b"\xff\xfe", b"\xfe\xff"):
        text = data.decode("utf-16", "replace")
    else:
        text = data.decode("utf-8-sig", "replace")
    return text.replace("\r\n", "\n")


class Package:
    """One run's files by name (`files`: name to (bytes, a reader of them)), wherever they are."""

    def __init__(self, name, files):
        self.name, self.files = name, files

    def text(self, name):
        return decode(self.files[name][1]()) if name in self.files else ""

    def size(self, name):
        return self.files[name][0]

    def named(self, pattern):
        return sorted((n for n in self.files if re.match(pattern, n, re.I)), key=natural)


def natural(name):
    return [int(p) if p.isdigit() else p for p in re.split(r"(\d+)", name)]


def group(name, entries):
    """Packages from (path inside, bytes, reader): one a folder that has a file of a run."""
    folders = {}
    for rel, size, read in entries:
        parts = [p for p in re.split(r"[\\/]+", rel) if p]
        if parts and KNOWN.match(parts[-1]):
            folders.setdefault("/".join(parts[:-1]), {})[parts[-1]] = (size, read)
    return [Package(f"{name}/{f}" if f else name, files) for f, files in sorted(folders.items())]


def load(path):
    """The packages in a folder or a zip."""
    path = Path(path)
    if path.is_file() and zipfile.is_zipfile(path):
        z = zipfile.ZipFile(path)
        return group(path.name, [(i.filename, i.file_size, lambda n=i.filename: z.read(n))
                                 for i in z.infolist() if not i.is_dir()])
    if path.is_dir():
        return group(path.name, [(str(p.relative_to(path)), p.stat().st_size, p.read_bytes)
                                 for p in sorted(path.rglob("*")) if p.is_file()])
    raise SystemExit(f"{path}: neither a folder nor a zip")


def fields(text):
    """The key=value fields of a line; a value may be in quotes."""
    return {k: v[1:-1] if v.startswith('"') else v for k, v in FIELD.findall(text)}


def keys(text):
    """key=value lines (run.txt, pc.txt): key to its values, in order."""
    out = {}
    for line in text.splitlines():
        k, eq, v = line.lstrip("\ufeff").partition("=")
        if eq and re.fullmatch(r"\w+", k):
            out.setdefault(k, []).append(v)
    return out


def crash(text):
    """A crash or hang file's reports, in order (the layer appends one after another, the first
    the cause): each its first line's fields (None for lines before any) and its sections."""
    reports, head, sections, name = [], None, {}, None
    for line in text.splitlines():
        if line.startswith("victory-crash"):
            if head is not None or sections:
                reports.append((head, sections))
            head, sections, name = fields(line[len("victory-crash"):]), {}, None
            continue
        m = SECTION.match(line)
        if m:
            name = m[1].lower()
            sections.setdefault(name, [])
        elif line.strip() or name:
            sections.setdefault(name or "", []).append(line)
    if head is not None or sections:
        reports.append((head, sections))
    return reports


def env(text):
    """env.txt: the variables the layer started with, and those set before start.cmd."""
    now, before = {}, {}
    for line in text.splitlines():
        m = ENV.match(line)
        if m:
            (before if m[1] else now)[m[2]] = m[3]
    return now, before


def recipe_text(text):
    """VAR=value lines as start.cmd's for /f reads them: # lines left out, the value as it is."""
    out = {}
    for line in text.splitlines():
        name, eq, value = line.partition("=")
        if eq and name and not name.startswith("#"):
            out.setdefault(name, value.lstrip("="))
    return out


def recipe(package, checkout):
    """The settings start.cmd starts from: windows\\recipe.env.txt over linux\\recipe.env.txt, as
    the session copied them, else as the checkout `checkout` has them."""
    out = {}
    for part in ("windows", "linux"):
        name = f"recipe-{part}.env.txt"
        file = checkout / part / "recipe.env.txt"
        text = package.text(name) if name in package.files else (file.read_text() if file.is_file() else "")
        for k, v in recipe_text(text).items():
            out.setdefault(k, v)
    return out
