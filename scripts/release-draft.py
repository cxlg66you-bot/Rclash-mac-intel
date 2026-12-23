"""Collect a local macOS draft, then publish the same verified set after signing."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys


def gh(*args):
    return subprocess.check_output(["gh", *args], text=True).strip()


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify_draft(tag, sha):
    release = json.loads(gh("release", "view", tag, "--json",
                            "tagName,isDraft,targetCommitish,body,assets"))
    if not release["isDraft"] or release["tagName"] != tag or release["targetCommitish"] != sha:
        raise SystemExit(f"Expected a local macOS draft for {tag} at {sha}")
    return release["body"].strip().splitlines(), {a["name"]: a["digest"] for a in release["assets"]}


def main(mode):
    tag = os.environ["RELEASE_TAG"]
    sha = os.environ["GITHUB_SHA"]
    public_key = os.environ["RCLASH_UPDATE_PUBLIC_KEY"]
    out = Path("output")
    mac = [out / f"Rclash-{tag}-macos-{arch}.{ext}" for arch in ("arm64", "x86_64") for ext in ("dmg", "zip")]
    notes, assets = verify_draft(tag, sha)
    if mode == "collect":
        for path in mac:
            gh("release", "download", tag, "--pattern", path.name, "--dir", str(out))
    sums = {p.name: digest(p) for p in mac}
    if notes != [public_key, *(f"{value}  {name}" for name, value in sums.items())]:
        raise SystemExit("Local public key or macOS checksums do not match")
    if any(assets.get(name) != "sha256:" + value for name, value in sums.items()):
        raise SystemExit("macOS assets changed in the draft")
    if mode == "collect":
        return

    # Retry interrupted uploads without overwriting a published asset.
    files = {p.name: "sha256:" + (sums.get(p.name) or digest(p)) for p in out.iterdir()}
    if len(files) != 8 or any(files.get(name) != value for name, value in assets.items()):
        raise SystemExit("Unexpected or modified draft assets")
    missing = files.keys() - assets.keys()
    if missing:
        gh("release", "upload", tag, *(str(out / name) for name in sorted(missing)))
    if verify_draft(tag, sha) != (notes, files):
        raise SystemExit("Draft changed or upload is incomplete")
    # A retry after tag creation must only use a tag on the original commit.
    ref = f"refs/tags/{tag}"
    refs = subprocess.check_output(["git", "ls-remote", "origin", ref, ref + "^{}"], text=True)
    targets = {name: value for value, name in (line.split() for line in refs.splitlines())}
    if targets:
        if targets.get(ref + "^{}", targets.get(ref)) != sha:
            raise SystemExit("Tag points to a different commit")
    elif os.environ["GITHUB_REF_TYPE"] == "tag":
        raise SystemExit("Release tag was removed")
    else:
        gh("api", "--method", "POST", "repos/{owner}/{repo}/git/refs",
           "-f", f"ref=refs/tags/{tag}", "-f", f"sha={sha}")
    prerelease = "-" in tag
    gh("release", "edit", tag, "--verify-tag", "--draft=false",
       "--prerelease" if prerelease else "--latest", "--notes-file", "release-notes.md")


if __name__ == "__main__":
    if sys.argv[1:] not in (["collect"], ["publish"]):
        raise SystemExit("usage: release-draft.py collect|publish")
    main(sys.argv[1])
