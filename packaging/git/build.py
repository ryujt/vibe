"""Build Vibe's local Git from its unmodified release archive.

Usage: python3 build.py OUTPUT_DIRECTORY [CC [CC_ARGUMENT ...]]
The resulting Helpers and Resources directories can be moved together.
Upstream archive and sha256sums.asc: https://www.kernel.org/pub/software/scm/git/
"""

import hashlib
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile


VERSION = "2.56.1"
SHA256 = "f0b0bf89264b9bd2e1c640363e7529643989da76281600473c50745cd34a607f"
archive = Path(__file__).resolve().with_name(f"git-{VERSION}.tar.xz")
if hashlib.sha256(archive.read_bytes()).hexdigest() != SHA256:
    sys.exit(f"Invalid SHA-256 for {archive.name}")

output = Path(sys.argv[1]).resolve()
output.mkdir(parents=True, exist_ok=True)
source = output / f"git-{VERSION}"
if not source.is_dir():
    # Extract separately so that an interrupted build can be retried.
    with tempfile.TemporaryDirectory(dir=output) as temp:
        subprocess.run(["tar", "-xf", archive, "-C", temp], check=True)
        (Path(temp) / source.name).rename(source)

# Git will find its own commands and templates relative to Helpers/git, even
# in an .app moved to another machine. Keep the C objects for incremental make.
make = [
    "make", "-j" + os.environ.get("NUM_JOBS", "4"),
    # Git uses PROFILE for profile-guided optimization; Cargo exports "debug"/"release".
    "CC=" + shlex.join(sys.argv[2:] or ["cc"]), "CFLAGS=-O2", "PROFILE=",
    "prefix=/vibe", "bindir=/vibe/Helpers", "gitexecdir=Helpers",
    "template_dir=Resources/git/templates", "RUNTIME_PREFIX=1",
    "NO_CURL=1", "NO_EXPAT=1", "NO_GETTEXT=1", "NO_OPENSSL=1",
    "NO_RUST=1", "NO_HOMEBREW=1", "NO_DARWIN_PORTS=1", "NO_FINK=1",
]
subprocess.run([*make, "git"], cwd=source, check=True)
subprocess.run(["make", "-C", "templates"], cwd=source, check=True)
helpers = output / "Helpers"
helpers.mkdir(exist_ok=True)
# A headless Vibe process may still be running Git during a development rebuild.
with tempfile.TemporaryDirectory(dir=output) as temp:
    binary = Path(temp) / "git"
    shutil.copy2(source / "git", binary)
    binary.replace(helpers / "git")
for alias in ["git-upload-pack", "git-upload-archive", "git-receive-pack"]:
    path = helpers / alias
    if not path.is_symlink():
        path.symlink_to("git")

resources = output / "Resources/git"
resources.mkdir(parents=True, exist_ok=True)
shutil.copytree(source / "templates/blt", resources / "templates", dirs_exist_ok=True)
shutil.copy2(source / "COPYING", resources / "COPYING")
