#!/bin/sh
# Makes the download for GitHub: Bhop-<version>.zip, in the folder above this one.
set -eu
cd "$(dirname "$0")"
if [ -f "$HOME/.cargo/env" ]; then . "$HOME/.cargo/env"; fi

# Bhop is built on other people's work, so their licenses go inside the app.
python3 - > app/Licenses.txt <<'PY'
import json, pathlib, subprocess

run = lambda *args: subprocess.run(args, check=True, capture_output=True, text=True).stdout
packages = {p["id"]: p for p in json.loads(run("cargo", "metadata", "--format-version", "1", "--locked"))["packages"]}
# Only what ends up in the app, so not the helpers that run while building it.
tree = run("cargo", "tree", "--edges", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}")
used = {tuple(line.split()[:2]) for line in tree.splitlines()}
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the
following conditions: The above copyright notice and this permission notice shall be included in all copies
or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""
print("Bhop is built with these open source packages. Thank you!")
for p in sorted(packages.values(), key=lambda p: p["name"]):
    if p["source"] is None or (p["name"], "v" + p["version"]) not in used:
        continue
    assert "MIT" in p["license"], p["name"] + " needs a look: " + p["license"]
    folder = pathlib.Path(p["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.name.upper().startswith(("LICENSE", "COPYING")))
    mit = [f for f in files if "MIT" in f.name.upper()] or [f for f in files if "Permission is hereby granted" in f.read_text()]
    text = mit[0].read_text().strip() if mit else "Copyright (c) " + ", ".join(p["authors"] or [p["name"] + " contributors"]) + "\n\n" + MIT
    print("\n" + "=" * 80 + f"\n{p['name']} {p['version']}\n{p['repository'] or ''}\n\n{text}")
PY

./build.sh
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
zip="../Bhop-$version.zip"
rm -f "$zip"
ditto -c -k --keepParent --norsrc --noextattr ../Bhop.app "$zip"
if strings -a ../Bhop.app/Contents/MacOS/Bhop | grep -q "$HOME"; then
    echo "The app still has your folder names in it."
    exit 1
fi
shasum -a 256 "$zip"
