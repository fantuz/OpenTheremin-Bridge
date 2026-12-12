"""Check that GitHub staged the tested packages and checksum manifest."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import sys


def verify(tag, releases, manifest):
    matches = [release for release in releases if release["tag_name"] == tag]
    if len(matches) != 1 or matches[0]["draft"] is not True:
        raise ValueError(f"Expected one unpublished draft for {tag}")
    release = matches[0]
    if release["published_at"] is not None or release["prerelease"] != ("-" in tag):
        raise ValueError(f"Unexpected publication or prerelease status for {tag}")

    expected = {}
    for line in manifest.decode("ascii").splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  ([A-Za-z0-9][A-Za-z0-9.+_-]*)", line)
        if not match:
            raise ValueError(f"Invalid SHA256SUMS entry: {line!r}")
        digest, name = match.groups()
        if name == "SHA256SUMS" or name in expected:
            raise ValueError(f"Unexpected or duplicate SHA256SUMS entry: {name}")
        expected[name] = digest
    if not expected:
        raise ValueError("SHA256SUMS contains no package checksums")
    expected["SHA256SUMS"] = hashlib.sha256(manifest).hexdigest()

    for asset in release["assets"]:
        name = asset["name"]
        digest = expected.pop(name, None)
        if digest is None:
            raise ValueError(f"Unexpected or duplicate GitHub asset: {name}")
        if asset["state"] != "uploaded" or asset["size"] <= 0:
            raise ValueError(f"Incomplete GitHub asset: {name}")
        if asset.get("digest") != f"sha256:{digest}":
            raise ValueError(f"GitHub SHA-256 differs from the tested digest: {name}")
    if expected:
        raise ValueError(f"Missing GitHub assets: {', '.join(sorted(expected))}")
    return len(release["assets"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("releases", type=Path, help="GitHub REST release list pages")
    parser.add_argument("manifest", type=Path, help="SHA256SUMS generated from tested packages")
    args = parser.parse_args()
    try:
        pages = json.loads(args.releases.read_bytes())
        count = verify(
            args.tag,
            (release for page in pages for release in page),
            args.manifest.read_bytes(),
        )
    except (KeyError, OSError, ValueError) as error:
        sys.exit(str(error))
    print(f"Verified {count} GitHub assets and the unpublished draft for {args.tag}.")


if __name__ == "__main__":
    main()
