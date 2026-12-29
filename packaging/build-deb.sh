#!/usr/bin/env bash
# Builds the Debian package: dist/plottracer_<version>_amd64.deb
#
#   packaging/build-deb.sh [version]
#
# It takes the place of PlotTracer 2 and of the plottracer-rust previews. Without a version it is a build of the day, newer
# to apt than 3.5.0 and older than 3.6.0.
# It installs on glibc 2.35 or newer (Ubuntu 22.04): see build-program.sh.
# /usr/lib/plottracer holds the program and, beside it, models/ (where the app looks first).
set -euo pipefail
umask 022
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
cd "$root"
version=${1:-3.6.0~dev$(date +%Y%m%d.%H%M)}
# what Help and --version say; Debian writes a version before the release with ~
export PLOTTRACER_VERSION=${version/\~/-}
stage=$root/dist/stage
rm -rf "$stage"
lib=$stage/usr/lib/plottracer
mkdir -p "$lib/models" "$stage/usr/bin" "$stage/DEBIAN"
"$here/build-program.sh" "$lib/plottracer"
[ "$("$lib/plottracer" --version)" = "PlotTracer $PLOTTRACER_VERSION" ] || { echo "the program does not say it is $PLOTTRACER_VERSION" >&2; exit 1; }
(cd "$root/models" && git ls-files NOTICE ocr-model figtype-model figdet-model marker-model) | while read -r f; do
  install -D -m 644 "$root/models/$f" "$lib/models/$f"
done
ln -s ../lib/plottracer/plottracer "$stage/usr/bin/plottracer"
install -D -m 644 "$here/io.katalystnord.plottracer.desktop" "$stage/usr/share/applications/io.katalystnord.plottracer.desktop"
install -D -m 644 "$root/build/icon.svg" "$stage/usr/share/icons/hicolor/scalable/apps/plottracer.svg"
doc=$stage/usr/share/doc/plottracer
install -D -m 644 "$root/LICENSE" "$doc/copyright"
install -m 644 "$root/NOTICE" "$doc/NOTICE"
install -m 644 "$root/icons/NOTICE" "$doc/NOTICE.icons"
# the libraries the program is linked with, from the program itself; the ones it opens while running by hand
mkdir -p "$root/dist/debian" && touch "$root/dist/debian/control"
linked=$(cd "$root/dist" && dpkg-shlibdeps -O --ignore-missing-info -e"$lib/plottracer" | sed -n 's/^shlibs:Depends=//p')
rm -rf "$root/dist/debian"
cat > "$stage/DEBIAN/control" <<CONTROL
Package: plottracer
Version: $version
Section: science
Priority: optional
Architecture: amd64
Depends: $linked, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libwayland-client0, libegl1, libvulkan1 | libgl1
Recommends: xdg-desktop-portal
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Maintainer: Katalyst Nord <https://github.com/katalystnord>
Homepage: https://plottracer.com
Conflicts: plottracer-rust
Replaces: plottracer-rust
Description: PlotTracer, plot digitizer
 Extracts the numbers from the figures in scientific papers, offline.
CONTROL
deb=$root/dist/plottracer_${version}_amd64.deb
dpkg-deb --root-owner-group --build "$stage" "$deb" >/dev/null
rm -rf "$stage"
echo "$deb"
dpkg-deb -f "$deb" Package Version Depends Installed-Size
