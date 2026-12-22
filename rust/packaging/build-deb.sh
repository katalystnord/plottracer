#!/usr/bin/env bash
# Builds a preview package of the Rust app: rust/dist/plottracer-rust_<version>_amd64.deb
#
#   rust/packaging/build-deb.sh [version]
#
# It is a package of its own name in its own folder, so it installs beside today's PlotTracer and replaces nothing.
# /usr/lib/plottracer-rust holds the program and, beside it, models/ (where the app looks first).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cd "$root/rust"
version=${1:-0.1.0~$(date +%Y%m%d.%H%M)}
CARGO_INCREMENTAL=0 "$root/rust/capped" cargo build --release -p plottracer-app
stage=$root/rust/dist/stage
rm -rf "$stage"
lib=$stage/usr/lib/plottracer-rust
mkdir -p "$lib/models" "$stage/usr/bin" "$stage/DEBIAN"
install -m 755 target/release/plottracer "$lib/plottracer-rust"
strip "$lib/plottracer-rust"
(cd "$root/ui" && git ls-files ocr-model figtype-model figdet-model figdet-model-card.md; echo figdet-model/detector.onnx) | sort -u | while read -r f; do
  install -D -m 644 "$root/ui/$f" "$lib/models/$f"
done
ln -s ../lib/plottracer-rust/plottracer-rust "$stage/usr/bin/plottracer-rust"
install -D -m 644 "$here/plottracer-rust.desktop" "$stage/usr/share/applications/plottracer-rust.desktop"
install -D -m 644 "$root/build/icon.svg" "$stage/usr/share/icons/hicolor/scalable/apps/plottracer-rust.svg"
doc=$stage/usr/share/doc/plottracer-rust
install -D -m 644 "$root/LICENSE" "$doc/copyright"
install -m 644 "$root/rust/NOTICE" "$doc/NOTICE"
install -m 644 "$root/icons/NOTICE" "$doc/NOTICE.icons"
# the libraries the program is linked with, from the program itself; the ones it opens while running by hand
mkdir -p "$root/rust/dist/debian" && touch "$root/rust/dist/debian/control"
linked=$(cd "$root/rust/dist" && dpkg-shlibdeps -O --ignore-missing-info -e"$lib/plottracer-rust" | sed -n 's/^shlibs:Depends=//p')
rm -rf "$root/rust/dist/debian"
cat > "$stage/DEBIAN/control" <<CONTROL
Package: plottracer-rust
Version: $version
Section: science
Priority: optional
Architecture: amd64
Depends: $linked, libxkbcommon0, libwayland-client0, libvulkan1 | libgl1
Recommends: xdg-desktop-portal
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Maintainer: Katalyst Nord <https://github.com/katalystnord>
Homepage: https://plottracer.com
Description: PlotTracer, preview of the Rust version
 Extracts the numbers from the figures in scientific papers, offline.
 This preview installs beside the regular plottracer package.
CONTROL
deb=$root/rust/dist/plottracer-rust_${version}_amd64.deb
dpkg-deb --root-owner-group --build "$stage" "$deb" >/dev/null
rm -rf "$stage"
echo "$deb"
dpkg-deb -f "$deb" Package Version Depends Installed-Size
