"""Build and smoke-test a native OpenTheremin Bridge release archive."""

import argparse
import gzip
import hashlib
import io
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile


NAME = "opentheremin-bridge"
GUI_NAME = f"{NAME}-gui"
ROOT = Path(__file__).resolve().parent.parent
TARGETS = {
    "x86_64-pc-windows-msvc": ("win32", f"{NAME}.exe", ".zip"),
    "aarch64-apple-darwin": ("darwin", NAME, ".tar.gz"),
    "x86_64-apple-darwin": ("darwin", NAME, ".tar.gz"),
    "x86_64-unknown-linux-gnu": ("linux", NAME, ".tar.gz"),
}


def sha256(content):
    return hashlib.sha256(content).hexdigest()


def run(command, *, cwd=ROOT, env=None):
    result = subprocess.run(
        command, cwd=cwd, env=env, capture_output=True,
        encoding="utf-8", errors="replace", timeout=30, check=False,
    )
    if result.returncode:
        raise RuntimeError(
            f"{command[-1]} exited with {result.returncode}\n"
            f"{result.stdout}{result.stderr}"
        )
    return result.stdout.strip(), result.stderr.strip()


def write_archive(path, entries):
    if path.suffix == ".zip":
        with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            for name, (content, mode) in entries.items():
                info = zipfile.ZipInfo(name)
                info.create_system = 3
                info.external_attr = (0o100000 | mode) << 16
                archive.writestr(info, content, compress_type=zipfile.ZIP_DEFLATED)
        return
    with path.open("wb") as stream, gzip.GzipFile(
        filename="", mode="wb", fileobj=stream, mtime=0,
    ) as compressed, tarfile.open(fileobj=compressed, mode="w") as archive:
        for name, (content, mode) in entries.items():
            info = tarfile.TarInfo(name)
            info.mode = mode
            info.size = len(content)
            archive.addfile(info, io.BytesIO(content))


def extract(path, destination, entries):
    # Only unpack the known, regular files that this invocation packaged.
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            if archive.namelist() != list(entries) or archive.testzip() is not None:
                raise RuntimeError("ZIP verification failed")
            archive.extractall(destination)
    else:
        with tarfile.open(path, "r:gz") as archive:
            members = archive.getmembers()
            if [member.name for member in members] != list(entries):
                raise RuntimeError("Unexpected tar archive entries")
            if any(not member.isfile() for member in members):
                raise RuntimeError("Tar archive contains a non-regular file")
            archive.extractall(destination, members=members, filter="data")
    for name, (content, mode) in entries.items():
        extracted = destination / name
        if extracted.read_bytes() != content:
            raise RuntimeError(f"Extracted content differs: {name}")
        if os.name != "nt" and extracted.stat().st_mode & 0o777 != mode:
            raise RuntimeError(f"Incorrect extracted mode: {name}")


def smoke_test(binary, gui, version):
    exported = binary.parent / "test companion.html"
    run([str(binary), "companion", str(exported)], cwd=binary.parent)
    if exported.read_bytes() != (binary.parent / "companion/phone-theremin.html").read_bytes():
        raise RuntimeError("CLI companion differs from packaged HTML")
    print("Companion export passed")
    env = os.environ.copy()
    if os.name == "nt":
        system_root = Path(os.environ["SystemRoot"])
        env["PATH"] = os.pathsep.join(map(str, (system_root / "System32", system_root)))
    else:
        env["PATH"] = "/usr/bin:/bin:/usr/sbin:/sbin"
        env.pop("LD_LIBRARY_PATH", None)
        env.pop("LD_PRELOAD", None)
        for key in tuple(env):
            if key.startswith("DYLD_"):
                env.pop(key)
    for argument, expected in (
        ("--version", f"{NAME} {version}"),
        ("--help", "Usage:"),
        ("list", "Serial ports:"),
    ):
        stdout, stderr = run([str(binary), argument], cwd=binary.parent, env=env)
        matched_output = stdout == expected if argument == "--version" else expected in stdout
        if not matched_output:
            raise RuntimeError(f"Unexpected {argument} output:\n{stdout}\n{stderr}")
        if argument == "list" and "MIDI outputs:" not in stdout:
            if sys.platform == "linux" and "MIDI outputs unavailable:" in stdout:
                print("The Linux runner has no usable MIDI sequencer. The CLI reported it.")
            else:
                raise RuntimeError(f"Missing native MIDI listing:\n{stdout}\n{stderr}")
        if sys.platform == "win32" and argument == "list":
            if not re.search(r"^Virtual MIDI (?:un)?available: ", stdout, re.MULTILINE):
                raise RuntimeError(f"Missing Windows MIDI feature: {stdout}")
            if "Cannot start the Windows MIDI host" in stdout:
                raise RuntimeError(f"Native MIDI helper did not start: {stdout}")
            helper = binary.parent / "Get-MIDI-Preview.exe"
            help_text, _ = run([str(helper), "--help"], cwd=binary.parent, env=env)
            if "--check" not in help_text:
                raise RuntimeError("Optional runtime helper failed its offline check")
        print(f"Extracted {argument} passed")
        if argument != "--help":
            print(stdout)
        if stderr:
            print(stderr, file=sys.stderr)
    for argument, expected in (
        ("--version", f"{GUI_NAME} {version}"),
        ("--smoke-window", "OpenTheremin Bridge GUI ready"),
    ):
        stdout, stderr = run([str(gui), argument], cwd=gui.parent, env=env)
        if stdout != expected:
            raise RuntimeError(f"Unexpected GUI {argument} output:\n{stdout}\n{stderr}")
        print(f"Extracted GUI {argument} passed: {stdout}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=TARGETS, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--gui-binary", type=Path, required=True, help="GUI executable")
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--source-commit", required=True)
    parser.add_argument("--minimum-os", required=True)
    parser.add_argument("--dependencies", type=Path, required=True)
    parser.add_argument("--signing", default="No project signature or notarization")
    parser.add_argument("--tag", help="Require this tag to match v<Cargo package version>")
    args = parser.parse_args()

    expected_platform, binary_name, extension = TARGETS[args.target]
    if sys.platform != expected_platform:
        parser.error(f"{args.target} requires a native {expected_platform} runner")
    with (ROOT / "Cargo.toml").open("rb") as manifest:
        version = tomllib.load(manifest)["package"]["version"]
    if args.tag is not None and args.tag != f"v{version}":
        parser.error(f"tag {args.tag!r} does not match Cargo version v{version}")
    checked_out, _ = run(["git", "rev-parse", "HEAD"])
    if not re.fullmatch(r"[0-9a-f]{40}", args.source_commit) or args.source_commit != checked_out:
        parser.error("--source-commit must match the full checked-out Git commit")

    binary = args.binary.read_bytes()
    gui = args.gui_binary.read_bytes()
    dependencies = args.dependencies.read_bytes()
    if not binary or not gui or not dependencies.strip():
        parser.error("an executable or dependency report is empty")
    rustc, _ = run(["rustc", "-vV"])
    cargo, _ = run(["cargo", "--version"])
    ci_image = " ".join(
        filter(None, (os.environ.get("ImageOS"), os.environ.get("ImageVersion")))
    ) or "local"
    build_info = (
        f"{NAME} {version}\n"
        f"Source commit: {args.source_commit}\n"
        f"Target: {args.target}\n"
        f"Build host: {platform.platform()}\n"
        f"CI image: {ci_image}\n"
        f"OS compatibility baseline: {args.minimum_os}\n"
        f"Signing: {args.signing}\n"
        f"Release profile: cargo build --locked --release --all-features --target {args.target}\n"
        f"Binary SHA-256: {sha256(binary)}\n"
        f"GUI binary SHA-256: {sha256(gui)}\n"
        f"Cargo.lock SHA-256: {sha256((ROOT / 'Cargo.lock').read_bytes())}\n"
        f"Cargo: {cargo}\n"
        f"Rust compiler:\n{rustc}\n"
    ).encode("utf-8")

    stem = f"{NAME}-v{version}-{args.target}"
    gui_name = f"{GUI_NAME}.exe" if expected_platform == "win32" else GUI_NAME
    entries = {
        f"{stem}/{binary_name}": (binary, 0o755),
        f"{stem}/{gui_name}": (gui, 0o755),
        f"{stem}/BUILD-INFO.txt": (build_info, 0o644),
        f"{stem}/DEPENDENCIES.txt": (dependencies, 0o644),
    }
    if expected_platform == "win32":
        for name in ("Windows.Devices.Midi2.dll", "Windows.Devices.Midi2.pri"):
            if (args.binary.parent / name).exists():
                parser.error(f"Use a clean release directory without {name}")
        for name in ("opentheremin-midi-host.exe", "Get-MIDI-Preview.exe", "Get-MIDI-Preview.cs"):
            data = (args.binary.parent / name).read_bytes()
            if not data:
                parser.error(f"Empty Windows component: {name}")
            entries[f"{stem}/{name}"] = (data, 0o755 if name.endswith(".exe") else 0o644)
            build_info += f"{name} SHA-256: {sha256(data)}\n".encode()
        entries[f"{stem}/BUILD-INFO.txt"] = (build_info, 0o644)
        guide = "docs/windows-midi-services.md"
        entries[f"{stem}/{guide}"] = ((ROOT / guide).read_bytes(), 0o644)
    for name in ("LICENSE", "README.md", "docs/releasing.md", "companion/phone-theremin.html"):
        entries[f"{stem}/{name}"] = ((ROOT / name).read_bytes(), 0o644)

    with tempfile.TemporaryDirectory(prefix="OpenTheremin Bridge smoke ") as scratch:
        scratch = Path(scratch)
        staged = scratch / (stem + extension)
        write_archive(staged, entries)
        destination = scratch / "extracted archive"
        extract(staged, destination, entries)
        smoke_test(destination / stem / binary_name, destination / stem / gui_name, version)
        digest = sha256(staged.read_bytes())
        args.output_dir.mkdir(parents=True, exist_ok=True)
        published = args.output_dir / staged.name
        shutil.copyfile(staged, published)
        if sha256(published.read_bytes()) != digest:
            raise RuntimeError("Archive checksum changed during publication staging")
        published.with_name(f"{published.name}.sha256").write_text(
            f"{digest}  {published.name}\n", encoding="ascii", newline="\n",
        )
    print(f"{digest}  {published}")


if __name__ == "__main__":
    sys.stdout.reconfigure(errors="backslashreplace")
    sys.stderr.reconfigure(errors="backslashreplace")
    main()
