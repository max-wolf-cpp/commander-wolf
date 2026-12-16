"""Collect original dependency notices for the exact Cargo/native build."""

import json
from pathlib import Path
import shutil
import sys


NOTICE_PREFIXES = ("license", "licence", "copying", "copyright", "notice", "unlicense")
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"

# These revisions all carry the same workspace LICENSE.md.
OBJC2_OPTIONS = "Zlib OR Apache-2.0 OR MIT"
OBJC2_FRAMEWORK_REVISION = "7b1abfd750a2cacaea71d6a56ecfb83cb7de560b"
OBJC2_REVISIONS = {
    ("dispatch2", "0.3.1", OBJC2_OPTIONS): "8852b424193ca41602281b3d7540d7c8ed51e49a",
    ("objc2", "0.6.5", "MIT"): "d7d2fa23ceaa5e6096c923b081040e5d81b3b9df",
    ("objc2-encode", "4.1.0", "MIT"): "8d214f5477365ffcbcbb7de058c86ed9a518efb7",
    ("objc2-app-kit", "0.3.2", OBJC2_OPTIONS): OBJC2_FRAMEWORK_REVISION,
    ("objc2-core-foundation", "0.3.2", OBJC2_OPTIONS): OBJC2_FRAMEWORK_REVISION,
    ("objc2-core-graphics", "0.3.2", OBJC2_OPTIONS): OBJC2_FRAMEWORK_REVISION,
    ("objc2-foundation", "0.3.2", "MIT"): OBJC2_FRAMEWORK_REVISION,
    ("objc2-io-surface", "0.3.2", OBJC2_OPTIONS): OBJC2_FRAMEWORK_REVISION,
}

# A provider's LICENSE was verified against these crates at the listed versions.
# Both sides must declare the same license and come from crates.io.
SHARED_LICENSES = {
    ("alloc-no-stdlib", "2.0.4", "BSD-3-Clause"): [("alloc-stdlib", "0.2.4")],
    ("error-code", "3.4.0", "BSL-1.0"): [("clipboard-win", "5.4.1")],
    ("mlua", "0.11.6", "MIT"): [("mlua-sys", "0.10.0")],
    ("djvu-rs", "0.30.1", "MIT"): [
        ("djvu-bitmap", "0.30.1"),
        ("djvu-bzz", "0.30.1"),
        ("djvu-iff", "0.30.1"),
        ("djvu-iw44", "0.30.1"),
        ("djvu-jb2", "0.30.1"),
        ("djvu-pixmap", "0.30.1"),
        ("djvu-zp", "0.30.1"),
    ],
}


def collect_licenses(root: Path, native_install: Path, metadata_path: Path, destination: Path) -> None:
    destination.mkdir()
    shutil.copytree(root / "Vendor/NvimWebDevicons", destination / "NvimWebDevicons", ignore=shutil.ignore_patterns("*.lua", "Light"))

    native_notices = native_install / "share/fox_media_term/licenses"
    if not native_notices.is_dir():
        raise RuntimeError(f"Native license installation is missing: {native_notices}")
    shutil.copytree(native_notices, destination / "Native")
    collect_rust_licenses(metadata_path, destination / "Rust")


def collect_rust_licenses(metadata_path: Path, destination: Path) -> None:
    metadata = json.loads(metadata_path.read_text(encoding="utf-8-sig"))
    resolved = {node["id"] for node in metadata["resolve"]["nodes"]}
    packages = sorted(metadata["packages"], key=lambda package: (package["name"], package["version"]))
    inventory = []

    for package in packages:
        if package["id"] not in resolved or package["source"] is None:
            continue
        source = Path(package["manifest_path"]).parent.resolve()
        notices = notice_files(source, package.get("license_file"))
        package_directory = destination / f"{package['name']}-{package['version']}"
        for notice in notices:
            target = package_directory / notice.relative_to(source)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(notice, target)

        inventory.append({
            "name": package["name"], "version": package["version"],
            "license": package.get("license"), "authors": package.get("authors", []),
            "source": package["source"], "repository": package.get("repository"),
            "notice_files": [str(path.relative_to(source)).replace("\\", "/") for path in notices],
        })

    supply_reviewed_notices(inventory, destination)
    destination.mkdir(parents=True, exist_ok=True)
    (destination / "dependencies.json").write_text(json.dumps(inventory, indent=2) + "\n", encoding="utf-8", newline="\n")


def supply_reviewed_notices(inventory: list[dict], destination: Path) -> None:
    reviewed = reviewed_notice_sources(inventory, destination)
    for package in inventory:
        if package["notice_files"]:
            continue

        name, version = package["name"], package["version"]
        notice = reviewed.get((name, version, package["license"])) if package["source"] == CRATES_IO else None
        if notice is None:
            print(
                f"Warning: no distributed notice file found for {name} {version}. See the license inventory.",
                file=sys.stderr,
            )
            continue

        source, origin = notice
        filename = origin.rsplit("/", 1)[-1]
        directory = destination / f"{name}-{version}"
        directory.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, directory / filename)
        package["notice_files"] = [filename]
        package["notice_source"] = origin


def reviewed_notice_sources(inventory: list[dict], destination: Path) -> dict[tuple[str, str, str], tuple[Path, str]]:
    reviewed = {
        ("whatlang", "0.18.0", "MIT"): (
            Path(__file__).with_name("LICENSE-whatlang-0.18.0"),
            "https://github.com/greyblake/whatlang-rs/blob/584009bbdbd715681fc1c144ac986814104bedbc/LICENSE",
        ),
    }
    for key, revision in OBJC2_REVISIONS.items():
        reviewed[key] = (
            Path(__file__).with_name("LICENSE-objc2.md"),
            f"https://github.com/madsmtm/objc2/blob/{revision}/LICENSE.md",
        )

    # Only reuse originals collected from the resolved build, regardless of crate order.
    for provider in inventory:
        if provider["source"] != CRATES_IO or "LICENSE" not in provider["notice_files"]:
            continue

        key = (provider["name"], provider["version"], provider["license"])
        for name, version in SHARED_LICENSES.get(key, ()):
            origin = f"{provider['name']}-{provider['version']}/LICENSE"
            reviewed[name, version, provider["license"]] = (destination / origin, origin)

    return reviewed


def notice_files(source: Path, license_file: str | None) -> list[Path]:
    notices = set()
    for path in source.rglob("*"):
        # Rust modules such as objc2-foundation's copying.rs implement APIs.
        # An explicit Cargo license_file is checked separately below.
        if path.suffix.lower() == ".rs" or not path.is_file():
            continue

        name = path.name.lower()
        inside_license_directory = any(part.lower() in {"licenses", "licences"} for part in path.relative_to(source).parts[:-1])
        if name.startswith(NOTICE_PREFIXES) or (inside_license_directory and path.suffix.lower() in {".txt", ".md", ".rst"}):
            if not path.resolve().is_relative_to(source):
                raise RuntimeError(f"License symlink leaves the crate source: {path}")
            notices.add(path)

    if license_file:
        path = source / license_file
        if not path.is_file() or not path.resolve().is_relative_to(source):
            raise RuntimeError(f"Invalid crate license_file: {path}")
        notices.add(path)
    return sorted(notices)
