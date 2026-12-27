#!/usr/bin/env bash
# Builds the Windows installer, on Windows (Git Bash): packaging/build-windows.sh [version]
# It needs Visual Studio's C++ tools and NSIS (makensis). Result: dist/plottracer_<version>_x64.exe
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
cd "$root"
version=${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
# what Help and --version say
export PLOTTRACER_VERSION=$version
cargo build --release -p plottracer-app --bin plottracer
stage=$root/dist/windows
rm -rf "$stage" && mkdir -p "$stage/models" "$stage/notices"
cp target/release/plottracer.exe "$stage/"
# the C++ runtime beside the program: a new Windows does not have it
crt=$(ls -d "/c/Program Files/Microsoft Visual Studio"/*/*/VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT | sort -V | tail -1)
cp "$crt"/{msvcp140,msvcp140_1,vcruntime140,vcruntime140_1}.dll "$stage/"
(cd models && git ls-files NOTICE ocr-model figtype-model figdet-model marker-model) | while read -r f; do
  mkdir -p "$stage/models/$(dirname "$f")" && cp "models/$f" "$stage/models/$f"
done
cp "$root/LICENSE" "$stage/notices/LICENSE.txt"; cp "$root/NOTICE" "$stage/notices/NOTICE.txt"; cp "$root/icons/NOTICE" "$stage/notices/NOTICE-icons.txt"
out=$root/dist/plottracer_${version}_x64.exe
export PATH="$PATH:/c/Program Files (x86)/NSIS"
MSYS2_ARG_CONV_EXCL='*' makensis "/DVERSION=$version" "/DSTAGE=$(cygpath -w "$stage")" "/DOUT=$(cygpath -w "$out")" "$(cygpath -w "$here/windows.nsi")"
ls -lh "$out"
