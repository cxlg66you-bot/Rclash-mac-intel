"""Build or reuse the pinned Concord desktop engine for the native host."""
from __future__ import annotations

import hashlib
import os
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request

REV = "0b9ec3d6200428f03647bda4de7a534878021aa7"
SHA256 = "09951474e403302178395fd6cafa2e6c24c1f02f91f4025c2f5495aff3fe7466"
CA_DIGEST = "a41b5d356aea97a529fe27e0f7316d2f9d946d75927476cf9cf1b90637d00505"
ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / ".cache" / (f"concord-{REV[:12]}" if os.name == "nt" else f"concord-{REV}")


def _macos_arch() -> str:
    arch = os.environ.get("RCLASH_MACOS_ARCH") or ""
    if not arch and sys.platform == "darwin":
        arch = os.uname().machine
    if arch == "arm64":
        arch = "aarch64"
    return arch or "host"


_PREBUILT_TAG = REV[:12]
if sys.platform == "darwin":
    _PREBUILT_TAG = f"{_PREBUILT_TAG}-{_macos_arch()}"
PREBUILT_DIR = ROOT / ".cache" / "concord-prebuilt" / _PREBUILT_TAG
EXE = "concord.exe" if os.name == "nt" else "concord"
LICENSE_FILES = ("LICENSE", "THIRD_PARTY_NOTICES.md")


def _download_bytes(url: str) -> bytes:
    if shutil.which("curl"):
        return subprocess.check_output(["curl", "-fsSL", "--retry", "3", url])
    with urllib.request.urlopen(url, timeout=60) as resp:
        return resp.read()


def _download_file(url: str, dest: Path) -> None:
    if shutil.which("curl"):
        subprocess.run(["curl", "-fsSL", "--retry", "3", "-o", str(dest), url], check=True)
        return
    dest.write_bytes(_download_bytes(url))


def _safe_extract_stripped(archive: Path, dest_dir: Path) -> None:
    dest_resolved = dest_dir.resolve()
    with tarfile.open(archive, "r:gz") as tf:
        for member in tf.getmembers():
            posix = PurePosixPath(member.name)
            parts = [p for p in posix.parts if p not in ("", ".")]
            if len(parts) <= 1:
                continue
            rel_parts = parts[1:]
            if any(p == ".." for p in rel_parts):
                raise SystemExit(f"Unsafe archive member path: {member.name}")
            relative = Path(*rel_parts)
            if relative.anchor:
                raise SystemExit(f"Absolute archive member path: {member.name}")
            target = dest_dir / relative
            if not target.resolve().is_relative_to(dest_resolved):
                raise SystemExit(f"Archive path escapes destination: {member.name}")

            if member.isdir():
                target.mkdir(parents=True, exist_ok=True)
            elif member.issym():
                link_target = (target.parent / member.linkname).resolve()
                if not link_target.is_relative_to(dest_resolved):
                    raise SystemExit(f"Unsafe symlink in archive: {member.name} -> {member.linkname}")
                target.parent.mkdir(parents=True, exist_ok=True)
                if target.exists() or target.is_symlink():
                    target.unlink()
                os.symlink(member.linkname, target)
            elif member.islnk():
                link_posix = PurePosixPath(member.linkname)
                link_parts = [p for p in link_posix.parts if p not in ("", ".")]
                if len(link_parts) <= 1 or any(p == ".." for p in link_parts[1:]):
                    raise SystemExit(f"Unsafe hardlink in archive: {member.name} -> {member.linkname}")
                link_target = dest_dir.joinpath(*link_parts[1:])
                if not link_target.resolve().is_relative_to(dest_resolved):
                    raise SystemExit(f"Hardlink escapes destination: {member.name}")
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(link_target, target)
            elif member.isfile():
                target.parent.mkdir(parents=True, exist_ok=True)
                src_f = tf.extractfile(member)
                if src_f is None:
                    continue
                with src_f, open(target, "wb") as out_f:
                    shutil.copyfileobj(src_f, out_f)
                if member.mode & 0o111:
                    os.chmod(target, 0o755)


def _rename_with_retry(src: Path, dst: Path) -> None:
    last_err: OSError | None = None
    for attempt in range(10):
        try:
            src.rename(dst)
            return
        except (PermissionError, OSError) as err:
            last_err = err
            if attempt < 9:
                time.sleep(0.3)
    if last_err is not None:
        raise last_err


def prepare_source() -> None:
    if (SOURCE / "Cargo.lock").is_file():
        return
    SOURCE.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SOURCE.parent) as tmp:
        src = Path(tmp) / "src"
        src.mkdir()
        archive = Path(tmp) / "source.tar.gz"
        _download_file(f"https://codeload.github.com/concord-net/concord/tar.gz/{REV}", archive)
        if hashlib.sha256(archive.read_bytes()).hexdigest() != SHA256:
            raise SystemExit("Concord archive checksum mismatch")
        _safe_extract_stripped(archive, src)
        _rename_with_retry(src, SOURCE)


def prepare() -> None:
    prepare_source()
    # Same trust bundle as Concord's release build.
    ca = SOURCE / "assets/ca-certificates.crt"
    if hashlib.sha256(ca.read_bytes()).hexdigest() != CA_DIGEST:
        pem = _download_bytes("https://curl.se/ca/cacert-2026-09-25.pem")
        if hashlib.sha256(pem).hexdigest() != CA_DIGEST:
            raise SystemExit("Concord CA bundle checksum mismatch")
        ca.write_bytes(pem)


def prebuilt_ready() -> bool:
    return (
        (PREBUILT_DIR / EXE).is_file()
        and all((PREBUILT_DIR / f"Concord-{name}").is_file() for name in LICENSE_FILES)
    )


def copy_to_prebuilt(bin_path: Path, license_dir: Path) -> None:
    PREBUILT_DIR.mkdir(parents=True, exist_ok=True)
    shutil.copy2(bin_path, PREBUILT_DIR / EXE)
    for name in LICENSE_FILES:
        shutil.copyfile(license_dir / name, PREBUILT_DIR / f"Concord-{name}")


def _stage_files(bin_path: Path, dest: Path, license_pairs: list[tuple[Path, Path]]) -> None:
    dest.mkdir(parents=True, exist_ok=True)
    shutil.copy2(bin_path, dest / EXE)
    for src, dst in license_pairs:
        shutil.copyfile(src, dst)
    if [p.name for p in dest.iterdir()] != [EXE]:
        raise SystemExit("Expected exactly one Concord engine")


def stage_from_prebuilt(dest: Path) -> None:
    _stage_files(
        PREBUILT_DIR / EXE,
        dest,
        [(PREBUILT_DIR / f"Concord-{name}", dest.parent / f"Concord-{name}") for name in LICENSE_FILES],
    )


def stage(dest: Path, rebuild: bool = False) -> None:
    if not rebuild:
        env_bin = os.environ.get("RCLASH_CONCORD_BIN")
        if env_bin:
            bin_path = Path(env_bin)
            if not bin_path.is_file():
                raise SystemExit(f"RCLASH_CONCORD_BIN does not exist: {bin_path}")
            if all((PREBUILT_DIR / f"Concord-{name}").is_file() for name in LICENSE_FILES):
                lic_pairs = [
                    (PREBUILT_DIR / f"Concord-{name}", dest.parent / f"Concord-{name}")
                    for name in LICENSE_FILES
                ]
            else:
                if not all((SOURCE / name).is_file() for name in LICENSE_FILES):
                    prepare_source()
                lic_pairs = [
                    (SOURCE / name, dest.parent / f"Concord-{name}")
                    for name in LICENSE_FILES
                ]
            _stage_files(bin_path, dest, lic_pairs)
            return

        if prebuilt_ready():
            stage_from_prebuilt(dest)
            return

        cached_bin = SOURCE / "target" / "release" / EXE
        if cached_bin.is_file() and all((SOURCE / name).is_file() for name in LICENSE_FILES):
            copy_to_prebuilt(cached_bin, SOURCE)
            stage_from_prebuilt(dest)
            return

    prepare()
    target = SOURCE / "target"
    cmd = ["cargo"]
    if shutil.which("rustup"):
        cmd.append("+1.100.0")
    cmd.extend(["build", "--locked", "--release", "-p", "concord-desktop"])

    env = dict(os.environ)
    env["CARGO_TARGET_DIR"] = str(target)
    if env.get("RCLASH_CONCORD_FAST") == "1" or env.get("CI") == "true":
        env.setdefault("CARGO_PROFILE_RELEASE_LTO", "thin")
        env.setdefault("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "4")

    subprocess.run(cmd, cwd=SOURCE, env=env, check=True)
    copy_to_prebuilt(target / "release" / EXE, SOURCE)
    stage_from_prebuilt(dest)


def main(argv: list[str]) -> None:
    args = argv[1:]
    if not args:
        raise SystemExit("Usage: release-core.py [--check-prebuilt | --prepare [--force] | [--rebuild] <dest>]")
    if args[0] == "--check-prebuilt":
        sys.exit(0 if prebuilt_ready() else 1)
    if args[0] == "--prepare":
        force = "--force" in args[1:]
        if not force and prebuilt_ready():
            return
        prepare()
        return

    rebuild = False
    if args[0] == "--rebuild":
        rebuild = True
        args = args[1:]
    if len(args) != 1:
        raise SystemExit("Usage: release-core.py [--check-prebuilt | --prepare [--force] | [--rebuild] <dest>]")
    stage(Path(args[0]), rebuild=rebuild)


if __name__ == "__main__":
    main(sys.argv)
