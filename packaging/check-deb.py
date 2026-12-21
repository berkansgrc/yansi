"""Run in a clean Pardus amd64 test image with python3-apt and current APT lists."""

import platform
import sys
from pathlib import Path

import apt.debfile

release = platform.freedesktop_os_release()
major = release["VERSION_ID"].split(".")[0]
expected = {"23": "libglib2.0-0", "25": "libglib2.0-0t64"}[major]
package = apt.debfile.DebPackage(str(Path(sys.argv[1]).resolve()))
if not package.check():
    sys.exit(package._failure_string)
if expected not in package.missing_deps:
    sys.exit(f"Expected {expected} among new dependencies in a clean image")
print(f"Pardus {release['VERSION_ID']} OK ({expected})")
