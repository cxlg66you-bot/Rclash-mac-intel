"""Sign the release metadata with the Ed25519 key matching the desktop builds."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile


def main():
    tag = os.environ.get("RELEASE_TAG") or os.environ["GITHUB_REF_NAME"]
    if not re.fullmatch(
        r"v(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?",
        tag,
    ):
        raise SystemExit("Expected a valid release tag")
    assets = {}
    for suffix in (
        "macos-arm64.zip", "macos-arm64.dmg", "macos-x86_64.zip",
        "macos-x86_64.dmg", "windows-x86_64-setup.exe",
        "windows-x86_64.zip", "linux-x86_64.tar.gz", "linux-x86_64.deb",
    ):
        path = Path(f"Rclash-{tag}-{suffix}")
        with path.open("rb") as source:
            digest = hashlib.file_digest(source, "sha256").hexdigest()
        assets[path.name] = {"size": path.stat().st_size, "sha256": digest}

    payload = json.dumps({"version": tag[1:], "assets": assets}, separators=(",", ":"))
    private = os.environ.pop("RCLASH_UPDATE_PRIVATE_KEY")
    public = os.environ["RCLASH_UPDATE_PUBLIC_KEY"]
    if not private or not re.fullmatch("[0-9a-fA-F]{64}", public):
        raise SystemExit("Configure RCLASH_UPDATE_PRIVATE_KEY and RCLASH_UPDATE_PUBLIC_KEY")
    with tempfile.TemporaryDirectory() as tmp:
        key = Path(tmp, "private.pem")
        key.write_text(private, encoding="ascii")
        der = subprocess.check_output([
            "openssl", "pkey", "-in", key, "-pubout", "-outform", "DER",
        ])
        # SubjectPublicKeyInfo for Ed25519 (OID 1.3.101.112) and 32 raw bytes.
        if der != bytes.fromhex("302a300506032b6570032100" + public):
            raise SystemExit("Ed25519 private key does not match the embedded public key")
        message = Path(tmp, "payload")
        message.write_bytes(payload.encode())
        signature = subprocess.check_output([
            "openssl", "pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", message,
        ])
    manifest = Path("Rclash-update.json")
    manifest.write_text(json.dumps({
        "payload": payload, "signature": signature.hex(),
    }), encoding="utf-8")
    checksums = {name: asset["sha256"] for name, asset in assets.items()}
    checksums[manifest.name] = hashlib.sha256(manifest.read_bytes()).hexdigest()
    Path("SHA256SUMS").write_text(
        "".join(f"{digest}  {name}\n" for name, digest in sorted(checksums.items())),
        encoding="ascii",
    )


if __name__ == "__main__":
    main()
