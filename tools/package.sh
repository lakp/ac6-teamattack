#!/usr/bin/env bash
# Builds the DLL and zips it with its me3 profile into target/.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo dll
python3 - <<'PY'
import re
import zipfile

name = "ac6-teamattack"
version = re.search(r'^version = "(.+)"', open("Cargo.toml").read(), re.M)[1]
path = f"target/{name}-{version}.zip"
with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
    z.write("target/x86_64-pc-windows-gnu/release/ac6_teamattack.dll", f"{name}/ac6_teamattack.dll")
    z.write(f"dist/{name}.me3", f"{name}/{name}.me3")
    for document in ("README.md", "NOTICE.md"):
        z.write(document, f"{name}/{document}")
print("wrote", path)
PY
