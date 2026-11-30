#!/usr/bin/env python3
"""Download a pinned Caddy oracle and verify a checked-in SHA-512 digest."""

import hashlib
import io
from pathlib import Path
import platform
import tarfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
VERSION = "2.11.9"
# From the release's caddy_2.11.9_checksums.txt, reviewed on 2026-11-29.
ASSETS = {
    ("Darwin", "arm64"): (
        "mac_arm64",
        "166a8fdd183dc597ebe3a12d71e2e8eb313ab673ae8d3e286cb92bb0078d04233"
        "c23347543f7d7e8285b44136416e6718b0d106afe973de8ede4d81b6809c6bb",
    ),
    ("Linux", "x86_64"): (
        "linux_amd64",
        "0e85544340290a16ce4bfb76fe7d65e9de1bf3a6e67f5ccfff30b30d27ea4c73e"
        "078077b7bf3e58ae60b6b12e44327705287059c775bca5782e8ee85ea7edd75",
    ),
}


def main():
    key = (platform.system(), platform.machine())
    if key not in ASSETS:
        raise SystemExit(f"No pinned download for {key}; provide your own Caddy v{VERSION} binary.")
    target, digest = ASSETS[key]
    name = f"caddy_{VERSION}_{target}.tar.gz"
    url = f"https://github.com/caddyserver/caddy/releases/download/v{VERSION}/{name}"
    request = urllib.request.Request(url, headers={"User-Agent": "rusty-caddy-compatibility"})
    with urllib.request.urlopen(request, timeout=60) as response:
        archive = response.read(64 * 1024 * 1024 + 1)
    if hashlib.sha512(archive).hexdigest() != digest:
        raise SystemExit("Caddy archive checksum mismatch; refusing to extract.")
    # Extract only the named executable, never archive paths or symlinks.
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as archive:
        member = archive.getmember("caddy")
        if not member.isfile() or member.size > 128 * 1024 * 1024:
            raise SystemExit("Unexpected Caddy executable in archive.")
        source = archive.extractfile(member)
        if source is None:
            raise SystemExit("Caddy archive contains no executable.")
        binary = source.read()
    destination = ROOT / ".tools" / f"caddy-v{VERSION}"
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_bytes(binary)
    destination.chmod(0o755)
    print(destination)


if __name__ == "__main__":
    main()
