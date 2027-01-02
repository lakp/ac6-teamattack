#!/usr/bin/env bash
# Builds the DLL and zips it with its me3 profile into target/. With the argument "dev", it is the dev build.
set -euo pipefail
cd "$(dirname "$0")/.."
build=${1:+-$1}
cargo "dll$build"
python3 - "$build" <<'PY'
import re
import sys
import zipfile

name = "ac6-teamattack"
version = re.search(r'^version = "(.+)"', open("Cargo.toml").read(), re.M)[1]
build = sys.argv[1]
profile = "dll-dev" if build else "release"
path = f"target/{name}-{version}{build}.zip"
with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
    z.write(f"target/x86_64-pc-windows-gnu/{profile}/ac6_teamattack.dll", f"{name}/ac6_teamattack.dll")
    z.write(f"dist/{name}.me3", f"{name}/{name}.me3")
    z.write("README.md", f"{name}/README.md")
print("wrote", path)
PY
