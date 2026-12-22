"""Store byte-identical packages once while preserving each signed-source snapshot's index."""
from collections import defaultdict
from contextlib import ExitStack
import hashlib
from pathlib import Path
import shutil
import tarfile
import tempfile

base = Path(__file__).resolve().parent
dist = base.parents[1] / "dist"
targets = [line.split()[:2] for line in (base / "targets.tsv").read_text().splitlines()]
source = (base / "installer.sh.in").read_text()


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


version = None
with ExitStack() as stack:
    temp = Path(stack.enter_context(tempfile.TemporaryDirectory(dir=dist)))
    files = defaultdict(dict)
    for distro, major in targets:
        key = f"{distro}:{major}"
        path = dist / f"{distro}-{major}.tar"
        archive = stack.enter_context(tarfile.open(path))
        index = archive.extractfile("Packages").read()
        files["Packages", hashlib.sha256(index).hexdigest()][key] = archive
        seen = set()
        for section in index.decode().strip().split("\n\n"):
            fields = dict(line.split(": ", 1) for line in section.splitlines()
                          if not line.startswith(" ") and ": " in line)
            name = fields["Filename"].removeprefix("./")
            if "/" in name or not name.endswith(".deb") or name in seen:
                raise ValueError(name)
            seen.add(name)
            with archive.extractfile(name) as package:
                sha = hashlib.file_digest(package, "sha256").hexdigest()
            if sha != fields["SHA256"]:
                raise ValueError(f"{key} bozuk paket: {name}")
            files[name, sha][key] = archive
            if name == "yansi.deb":
                version = version or fields["Version"]
                if (fields["Package"] != "yansi" or fields["Version"] != version
                        or sha != digest(dist / f"yansi_{version}_amd64.deb")):
                    raise ValueError(f"{key} Yansı sürümü uyuşmuyor")
        if "yansi.deb" not in seen:
            raise ValueError(f"{key} Yansı eksik")
        print(key, len(seen))

    # Each group belongs to the exact same set of targets. Never merge APT indexes.
    groups = defaultdict(list)
    for (name, _), owners in files.items():
        groups[tuple(owners)].append((name, next(iter(owners.values()))))
    manifest = defaultdict(list)
    parts = []
    position = 0
    for owners, entries in groups.items():
        part = temp / f"{len(parts)}.tar"
        parts.append(part)
        with tarfile.open(part, "w") as out:
            for name, archive in entries:
                member = archive.getmember(name)
                if not member.isfile():
                    raise ValueError(name)
                with archive.extractfile(member) as stream:
                    out.addfile(member, stream)
        size = part.stat().st_size
        chunk = f"{position}:{size}:{digest(part)}"
        for owner in owners:
            manifest[owner].append(chunk)
        position += size

    cases = [f"{owner}) chunks=({' '.join(chunks)}) ;;" for owner, chunks in manifest.items()]
    source = source.replace("@TARGETS@", "\n        ".join(cases)).replace("@VERSION@", version)
    offset = 0
    while True:
        header = source.replace("@OFFSET@", str(offset)).encode()
        if offset == len(header):
            break
        offset = len(header)
    target = dist / f"Yansi-{version}-Pardus-Debian-amd64.run"
    staged = temp / target.name
    with staged.open("wb") as stream:
        stream.write(header)
        for part in parts:
            with part.open("rb") as bundle:
                shutil.copyfileobj(bundle, stream)
    staged.chmod(0o755)
    staged.replace(target)
    target.with_suffix(".run.sha256").write_text(f"{digest(target)}  {target.name}\n")
    print(target)
