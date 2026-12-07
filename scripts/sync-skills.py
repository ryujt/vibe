"""Refresh Vibe's app-scoped SmartMD project-guides from the current local working tree."""
import argparse
import filecmp
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "internal" / "agent" / "skills" / "project-guides"
EXCLUDED_DIRECTORIES = {"node_modules", "__pycache__", "dist", "build", "target", "venv"}
CREDENTIAL_NAMES = {"credentials", "oauth_creds", "secrets", "tokens", "id_rsa", "id_ed25519"}
CREDENTIAL_SUFFIXES = {".pem", ".key", ".p12", ".pfx", ".keystore"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", nargs="?", type=Path,
                        default=os.getenv("VIBE_PROJECT_GUIDES") or next(
                            (p / "project-guides" for p in ROOT.parents if (p / "project-guides/installer/agent-skills.sh").is_file()),
                            ROOT.parent / "project-guides"))
    source = parser.parse_args().source.expanduser().resolve()
    installer = source / "installer" / "agent-skills.sh"
    if not installer.is_file():
        parser.error(f"project-guides installer missing in {source}")
    # Use the upstream generator for its canonical entry point and metadata.
    # Only the shared directory is embedded in Vibe.
    with tempfile.TemporaryDirectory(dir=TARGET.parent) as temp:
        work = Path(temp)
        subprocess.run(["sh", str(installer), "codex", str(work / "upstream"), "--smartmd"],
                       check=True, stdout=subprocess.DEVNULL)
        shared = work / "upstream" / "project-guides"
        profile = shared / "guides" / "diagram-output-guide.md"
        expected = source / "guides" / "tools" / "smartmd-output.md"
        if not expected.is_file() or not profile.is_file() or not filecmp.cmp(profile, expected, shallow=False):
            raise ValueError("upstream installer did not select the SmartMD diagram output profile")
        fresh = work / "project-guides"
        fresh.mkdir()
        for path in sorted(shared.rglob("*")):
            rel = path.relative_to(shared)
            if any(p.startswith(".") or p in EXCLUDED_DIRECTORIES for p in rel.parts):
                continue
            if path.is_symlink():
                raise ValueError(f"symbolic link in upstream skill: {rel}")
            if not path.is_file():
                continue
            if path.stem.lower() in CREDENTIAL_NAMES or path.suffix.lower() in CREDENTIAL_SUFFIXES:
                continue
            dest = fresh / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, dest)
        for path in source.iterdir():
            if path.name.split(".")[0].upper() in {"LICENSE", "LICENCE", "NOTICE", "COPYING"} and path.is_file():
                shutil.copyfile(path, fresh / path.name)
        if TARGET.exists():
            before = {p.relative_to(TARGET) for p in TARGET.rglob("*") if p.is_file()}
            after = {p.relative_to(fresh) for p in fresh.rglob("*") if p.is_file()}
            if before == after and all(filecmp.cmp(TARGET / p, fresh / p, shallow=False) for p in after):
                print(f"project-guides is current ({len(after)} files)")
                return
            TARGET.rename(work / "previous")
        try:
            fresh.rename(TARGET)
        except OSError:
            if (work / "previous").exists():
                (work / "previous").rename(TARGET)
            raise
        print(f"Refreshed {len([p for p in TARGET.rglob('*') if p.is_file()])} project-guides files")


if __name__ == "__main__":
    main()
