#!/usr/bin/env bash
# Builds the Rust app as one file that runs without installing: dist/PlotTracer-<version>-x86_64.AppImage
#
#   packaging/build-appimage.sh [version]
#
# It starts on glibc 2.35 or newer (Ubuntu 22.04): see build-program.sh. The graphics and window libraries are the system's own.
set -euo pipefail
umask 022
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
cd "$root"
version=${1:-3.4.0-dev$(date +%Y%m%d.%H%M)}
export PLOTTRACER_VERSION=$version

# the part of an AppImage that opens it: the AppImage project's own (MIT), which needs no libfuse2
runtime=$HOME/.cache/plottracer-appimage/runtime-x86_64
sum=617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46
if ! echo "$sum  $runtime" | sha256sum -c --quiet 2>/dev/null; then
  mkdir -p "$(dirname "$runtime")"
  curl -fsSL -o "$runtime" https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64
  echo "$sum  $runtime" | sha256sum -c --quiet || { echo "the AppImage runtime is not the one this script knows: check it, then change sum" >&2; exit 1; }
fi

dir=$root/dist/AppDir
rm -rf "$dir"
lib=$dir/usr/lib/plottracer
mkdir -p "$lib/models"
"$here/build-program.sh" "$lib/plottracer"
(cd "$root/models" && git ls-files NOTICE ocr-model figtype-model figdet-model marker-model) | while read -r f; do
  install -D -m 644 "$root/models/$f" "$lib/models/$f"
done
# not every system with X11 has these two; the rest of the window libraries come with X11 itself
for l in libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
  install -m 644 "$(realpath "$(ldconfig -p | awk -v l="$l" '$1 == l && /x86-64/ { print $NF; exit }')")" "$lib/$l"
done
objdump -p "$lib/plottracer" | grep ' RPATH.*\$ORIGIN' >/dev/null || { echo "the program does not look beside itself for its libraries" >&2; exit 1; }
ln -s usr/lib/plottracer/plottracer "$dir/AppRun"
install -m 644 "$here/io.katalystnord.plottracer.desktop" "$dir/io.katalystnord.plottracer.desktop"
install -m 644 "$root/build/icon.svg" "$dir/plottracer.svg"
ln -s plottracer.svg "$dir/.DirIcon"
doc=$dir/usr/share/doc/plottracer
install -D -m 644 "$root/LICENSE" "$doc/copyright"
install -m 644 "$root/NOTICE" "$doc/NOTICE"
for l in libxkbcommon-x11-0 libxcb-xkb1; do install -m 644 "/usr/share/doc/$l/copyright" "$doc/copyright.$l"; done
install -m 644 "$root/icons/NOTICE" "$doc/NOTICE.icons"

out=$root/dist/PlotTracer-$version-x86_64.AppImage
rm -f "$out.squashfs"
mksquashfs "$dir" "$out.squashfs" -root-owned -noappend -comp zstd -no-progress -quiet
cat "$runtime" "$out.squashfs" > "$out"
chmod 755 "$out"
rm -rf "$out.squashfs" "$dir"
ls -lh "$out"
