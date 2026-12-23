"""Copy an immutable GitHub stable release to Gitee, resuming missing assets."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

SOURCE = "2716190547/Rclash"
TARGET = "zeng_sc/rclash-releases"
API = f"https://gitee.com/api/v5/repos/{TARGET}"
PACKAGE_SUFFIXES = (
    "macos-arm64.zip",
    "windows-x86_64-setup.exe",
    "linux-x86_64.deb",
    "macos-arm64.dmg",
    "macos-x86_64.zip",
    "macos-x86_64.dmg",
    "windows-x86_64.zip",
    "linux-x86_64.tar.gz",
)
METADATA = ("SHA256SUMS", "Rclash-update.json")
TAG_RE = re.compile(r"v[0-9]+\.[0-9]+\.[0-9]+")


def _load_headers():
    token = os.environ.pop("GITEE_TOKEN", None) or os.environ.pop("GITEE_RELEASE_TOKEN", None)
    if not token:
        raise RuntimeError("Missing GITEE_TOKEN environment variable")
    return {
        "Authorization": "Bearer " + token,
        "User-Agent": "Rclash-release-mirror",
    }


HEADERS = _load_headers()


def expected_assets(tag):
    packages = [f"Rclash-{tag}-{suffix}" for suffix in PACKAGE_SUFFIXES]
    return packages, list(METADATA)


def api(path, payload=None, method=None):
    req_method = method or ("POST" if payload is not None else "GET")
    data = json.dumps(payload).encode() if payload is not None else None
    for attempt in range(1, 4):
        req = urllib.request.Request(
            API + path,
            headers={**HEADERS, "Content-Type": "application/json"},
            data=data,
            method=req_method,
        )
        try:
            with urllib.request.urlopen(req, timeout=60) as response:
                return json.load(response)
        except urllib.error.HTTPError as error:
            if error.code in (429, 500, 502, 503, 504) and attempt < 3:
                time.sleep(2 * attempt)
                continue
            raise
        except (urllib.error.URLError, TimeoutError):
            if attempt < 3:
                time.sleep(2 * attempt)
                continue
            raise


def present(release, name):
    tag = release["tag_name"]
    expected = f"https://gitee.com/{TARGET}/releases/download/{tag}/{name}"
    for asset in release.get("assets") or []:
        if asset["name"] == name:
            if asset["browser_download_url"] != expected:
                raise ValueError(f"Unexpected mirror URL for {name}")
            return True
    return False


def load_github_release(requested=None):
    if requested == "":
        requested = None
    if requested and not TAG_RE.fullmatch(requested):
        raise ValueError("Expected vX.Y.Z")
    source = json.loads(subprocess.check_output([
        "gh", "release", "view", *([requested] if requested else []), "--repo", SOURCE,
        "--json", "tagName,body,isDraft,isPrerelease,assets",
    ]))
    tag = source["tagName"]
    if source["isDraft"] or source["isPrerelease"] or not TAG_RE.fullmatch(tag):
        raise ValueError("Only published stable releases can be mirrored")
    assets = {asset["name"]: asset["digest"] for asset in source["assets"]}
    packages, metadata = expected_assets(tag)
    names = packages + metadata
    if not all(assets.get(name) for name in names):
        raise ValueError("Incomplete GitHub release or missing digests")
    return tag, source, assets, packages, metadata


def get_gitee_release(tag):
    try:
        return api("/releases/tags/" + tag)
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def get_or_create_gitee_release(tag, source, prerelease_on_create=True):
    release = get_gitee_release(tag)
    # Gitee can return HTTP 200 with JSON null before a repository's first release.
    if release is None:
        release = api("/releases", {
            "tag_name": tag,
            "target_commitish": "master",
            "name": "Rclash " + tag,
            "body": source["body"] or f"https://github.com/{SOURCE}/releases/tag/{tag}",
            "prerelease": prerelease_on_create,
        })
    return release


def publish_gitee_release(release, tag, source):
    if not release.get("prerelease"):
        return release
    updated = api(
        f"/releases/{release['id']}",
        {
            "tag_name": tag,
            "name": release.get("name") or f"Rclash {tag}",
            "body": release.get("body") or source["body"] or f"https://github.com/{SOURCE}/releases/tag/{tag}",
            "prerelease": False,
        },
        method="PATCH",
    )
    if updated.get("prerelease"):
        raise RuntimeError(f"Failed to mark Gitee release {tag} as non-prerelease")
    return updated


def download_and_verify(tag, names, assets, dest_dir):
    if not names:
        return
    args = ["gh", "release", "download", tag, "--repo", SOURCE, "--dir", str(dest_dir), "--clobber"]
    for name in names:
        args.extend(["--pattern", name])
    for attempt in range(1, 4):
        try:
            subprocess.run(args, check=True)
            break
        except subprocess.CalledProcessError:
            if attempt == 3:
                raise
            time.sleep(2 * attempt)
    for name in names:
        with (Path(dest_dir) / name).open("rb") as f:
            digest = hashlib.sha256()
            for chunk in iter(lambda: f.read(1024 * 1024), b""):
                digest.update(chunk)
            if "sha256:" + digest.hexdigest() != assets[name]:
                raise ValueError(f"GitHub digest mismatch for {name}")


def write_github_output(values):
    output_path = os.environ.get("GITHUB_OUTPUT")
    if not output_path:
        return
    with open(output_path, "a", encoding="utf-8") as f:
        for key, value in values.items():
            f.write(f"{key}={value}\n")


def upload(release, path):
    config_lines = [f"header = {json.dumps(k + ': ' + v)}" for k, v in HEADERS.items()]
    config_lines.append('header = "Expect:"')
    config = "\n".join(config_lines) + "\n"

    size = path.stat().st_size
    base_cmd = [
        "curl", "--http1.1", "--silent", "--show-error", "--fail", "--config", "-",
        "--connect-timeout", "20", "--output", "/dev/null",
        "--write-out", "http=%{http_code} size_up=%{size_upload} speed_up=%{speed_upload} time=%{time_total}",
    ]
    if size >= 1024 * 1024:
        base_cmd.extend(["--speed-limit", "32768", "--speed-time", "30", "--max-time", "300"])
    else:
        base_cmd.extend(["--max-time", "90"])
    base_cmd.extend([
        "--form", f"file=@{path};type=application/octet-stream",
        f"{API}/releases/{release['id']}/attach_files",
    ])

    for attempt in range(1, 6):
        print(f"Uploading {path.name} ({size} bytes, attempt {attempt}/5)")
        started = time.monotonic()
        result = subprocess.run(base_cmd, text=True, input=config, capture_output=True)
        stats = result.stdout.strip()
        stderr = result.stderr.strip()
        print(f"Result {path.name} (attempt {attempt}): exit={result.returncode} {stats}")
        if stderr:
            print(f"Stderr {path.name} (attempt {attempt}): {stderr}")
        # The server may have completed the upload even if curl timed out.
        if present(api("/releases/tags/" + release["tag_name"]), path.name):
            print(f"Uploaded {path.name} in {time.monotonic() - started:.1f}s")
            return
        print(f"Missing {path.name} after curl exit {result.returncode}")
        if attempt < 5:
            time.sleep(5 * attempt)
    raise RuntimeError(f"Upload failed for {path.name}")


def cmd_prepare(requested=None):
    tag, source, _, packages, metadata = load_github_release(requested)
    release = get_or_create_gitee_release(tag, source, prerelease_on_create=True)
    missing_packages = [name for name in packages if not present(release, name)]
    missing_metadata = [name for name in metadata if not present(release, name)]
    complete = not missing_packages and not missing_metadata and not release.get("prerelease")
    print(
        f"Prepared {tag}: prerelease={bool(release.get('prerelease'))}, "
        f"missing_packages={len(missing_packages)}, missing_metadata={len(missing_metadata)}"
    )
    write_github_output({
        "tag": tag,
        "missing_packages": json.dumps(missing_packages),
        "has_missing_packages": "true" if missing_packages else "false",
        "complete": "true" if complete else "false",
    })


def cmd_upload_asset(requested, asset_name):
    tag, _, assets, packages, metadata = load_github_release(requested)
    if asset_name not in packages + metadata:
        raise ValueError(f"Unexpected asset name: {asset_name}")
    release = get_gitee_release(tag)
    if release is None:
        raise RuntimeError(f"Gitee release {tag} not prepared")
    if present(release, asset_name):
        print(f"Already present: {asset_name}")
        return
    with tempfile.TemporaryDirectory() as tmp:
        download_and_verify(tag, [asset_name], assets, tmp)
        upload(release, Path(tmp) / asset_name)


def cmd_finalize(requested):
    tag, source, assets, packages, metadata = load_github_release(requested)
    release = get_gitee_release(tag)
    if release is None:
        raise RuntimeError(f"Gitee release {tag} not prepared")
    if not all(present(release, name) for name in packages):
        raise RuntimeError("Incomplete Gitee packages")
    missing_metadata = [name for name in metadata if not present(release, name)]
    if missing_metadata:
        with tempfile.TemporaryDirectory() as tmp:
            download_and_verify(tag, missing_metadata, assets, tmp)
            for name in missing_metadata:
                upload(release, Path(tmp) / name)
    current = get_gitee_release(tag)
    names = packages + metadata
    if current is None or not all(present(current, name) for name in names):
        raise RuntimeError("Incomplete Gitee mirror")
    publish_gitee_release(current, tag, source)
    print(f"Verified all {len(names)} Gitee assets for {tag}")


def mirror(requested=None):
    tag, source, assets, packages, metadata = load_github_release(requested)
    names = packages + metadata
    release = get_or_create_gitee_release(tag, source, prerelease_on_create=True)
    missing = [name for name in names if not present(release, name)]
    if not missing:
        if release.get("prerelease"):
            publish_gitee_release(release, tag, source)
        print(f"{tag} is already complete")
        return

    workers = max(1, int(os.environ.get("MIRROR_WORKERS", "1")))
    with tempfile.TemporaryDirectory() as tmp:
        download_and_verify(tag, missing, assets, tmp)
        missing_packages = [name for name in packages if name in missing]
        if missing_packages:
            if workers == 1:
                for name in missing_packages:
                    upload(release, Path(tmp) / name)
            else:
                with ThreadPoolExecutor(max_workers=workers) as pool:
                    list(pool.map(lambda name: upload(release, Path(tmp) / name), missing_packages))
        current = get_gitee_release(tag)
        if current is None or not all(present(current, name) for name in packages):
            raise RuntimeError("Incomplete Gitee packages")
        for name in metadata:
            if name in missing:
                upload(release, Path(tmp) / name)
    current = get_gitee_release(tag)
    if current is None or not all(present(current, name) for name in names):
        raise RuntimeError("Incomplete Gitee mirror")
    publish_gitee_release(current, tag, source)
    print(f"Verified all {len(names)} Gitee assets for {tag}")


def main(argv):
    if len(argv) >= 1 and argv[0] == "prepare":
        cmd_prepare(*argv[1:])
    elif len(argv) == 3 and argv[0] == "upload-asset":
        cmd_upload_asset(argv[1], argv[2])
    elif len(argv) == 2 and argv[0] == "finalize":
        cmd_finalize(argv[1])
    elif len(argv) >= 1 and argv[0] == "sync":
        mirror(*argv[1:])
    else:
        mirror(*argv)


if __name__ == "__main__":
    main(sys.argv[1:])
