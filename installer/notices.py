"""Write THIRD-PARTY-NOTICES.txt: the licences of everything that is inside Monsun.

    python installer/notices.py            writes it; run it when Cargo.lock changes
    python installer/notices.py --check    fails if it isn't up to date, as CI does

The Rust libraries come from Cargo, with the licence files in their packages. The C and C++ ones that
two of them bring along are in licenses/native.txt, by hand: when wxdragon-sys or prism-sys changes
version, compare that file with the licences in the new one, then set the version here.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
OUTPUT = REPO / "THIRD-PARTY-NOTICES.txt"
NATIVE = REPO / "installer" / "licenses" / "native.txt"
NATIVE_CHECKED = {"wxdragon-sys": "0.9.25", "prism-sys": "0.1.7"}
TARGETS = ["x86_64-pc-windows-msvc", "aarch64-apple-darwin", "x86_64-apple-darwin"]
# Any other licence stops this script, so that someone reads it first.
KNOWN = {
    "0BSD", "Apache-2.0", "BSD-1-Clause", "BSD-2-Clause", "BSD-3-Clause", "CC0-1.0", "ISC",
    "LLVM-exception", "MIT", "MIT-0", "MPL-2.0", "Unicode-3.0", "Unlicense", "Zlib",
}  # fmt: skip
LICENCE_FILE = re.compile(r"(licen[cs]e|copying|copyright|notice|unlicense)", re.IGNORECASE)
RULE = "-" * 80

MIT = """\
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""

INTRO = """\
Monsun is under the MIT License. It includes the libraries below, by other people, each under its own
licence. Where a library offers a choice of licences, Monsun uses it under any of them.

This file is written by installer/notices.py.
"""


def packages_inside():
    """The packages that end up in the desktop program on some system, without build and test tools.

    It starts from the app itself: the workspace's other members, such as the iOS bridge, aren't in the
    installers.
    """
    inside = {}
    for target in TARGETS:
        command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]
        metadata = json.loads(subprocess.run(command, cwd=REPO, check=True, stdout=subprocess.PIPE).stdout)
        packages = {package["id"]: package for package in metadata["packages"]}
        nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
        app = next(p["id"] for p in metadata["packages"] if p["name"] == "monsun" and p["id"] in metadata["workspace_members"])
        left, seen = [app], set()
        while left:
            id = left.pop()
            if id in seen:
                continue
            seen.add(id)
            for dependency in nodes[id]["deps"]:
                if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                    left.append(dependency["pkg"])
        inside.update((id, packages[id]) for id in seen - set(metadata["workspace_members"]))
    return sorted(inside.values(), key=lambda package: (package["name"], package["version"]))


def clean(text):
    lines = [line.rstrip() for line in text.replace("\f", "\n").splitlines()]
    return re.sub(r"\n{3,}", "\n\n", "\n".join(lines)).strip("\n")


def licence_text(package):
    expression = package["license"] or ""
    unknown = set(re.findall(r"[\w.-]+", expression)) - KNOWN - {"AND", "OR", "WITH"}
    if unknown or not expression:
        sys.exit(f"{package['name']} is under {expression or 'no named licence'}: read it, then add it to KNOWN.")
    folder = Path(package["manifest_path"]).parent
    files = sorted(
        (file for file in folder.iterdir() if file.is_file() and LICENCE_FILE.match(file.name)),
        key=lambda file: file.name.lower(),
    )
    # One licence is enough where there's a choice; the shortest is MIT.
    if "MIT" in re.findall(r"[\w.-]+", expression) and "AND" not in expression:
        mit = [file for file in files if re.search(r"\bmit\b", file.name, re.IGNORECASE)]
        if mit:
            files = mit + [file for file in files if re.match(r"(notice|copyright)", file.name, re.IGNORECASE)]
    texts = [clean(file.read_text(encoding="utf-8-sig", errors="replace")) for file in files]
    if texts:
        return "\n\n".join(texts)
    if not re.search(r"\bMIT\b(?!-)", expression):
        sys.exit(f"{package['name']} has no licence file, and isn't under MIT.")
    authors = ", ".join(re.sub(r"\s*<.*?>", "", author) for author in package["authors"])
    return f"MIT License\n\nCopyright (c) {authors or 'the ' + package['name'] + ' authors'}\n\n{MIT}"


def source(package):
    if (package["source"] or "").startswith("git+"):
        return package["source"].removeprefix("git+")
    return f"https://crates.io/crates/{package['name']}/{package['version']}"


def notices():
    packages = packages_inside()
    versions = {package["name"]: package["version"] for package in packages}
    for name, checked in NATIVE_CHECKED.items():
        if versions.get(name) != checked:
            sys.exit(f"{name} is now {versions.get(name)}, not {checked}: see the top of this script.")

    # Libraries with the same licence, to the letter, share one copy.
    groups = {}
    for package in packages:
        expression = package["license"].replace("/", " OR ")
        groups.setdefault((expression, licence_text(package)), []).append(package)

    parts = [INTRO, "RUST LIBRARIES\n==============\n"]
    parts.append(f"{RULE}\nThe Rust standard library (https://github.com/rust-lang/rust)\nMIT OR Apache-2.0\n")
    parts.append(f"Copyright (c) The Rust Project Contributors\n\n{MIT}\n")
    for (expression, text), users in groups.items():
        names = "\n".join(f"{user['name']} {user['version']} ({source(user)})" for user in users)
        parts.append(f"{RULE}\n{names}\n{expression}\n")
        parts.append(text + "\n")
    parts.append(clean(NATIVE.read_text(encoding="utf-8")) + "\n")
    return "\n".join(parts)


def main():
    text = notices()
    if "--check" not in sys.argv[1:]:
        OUTPUT.write_text(text, encoding="utf-8", newline="\n")
    elif not OUTPUT.exists() or OUTPUT.read_text(encoding="utf-8") != text:
        sys.exit(f"{OUTPUT.name} is out of date: run python installer/notices.py")


if __name__ == "__main__":
    main()
