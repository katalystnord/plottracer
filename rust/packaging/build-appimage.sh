#!/usr/bin/env bash
# Builds the Rust app as one file that runs without installing: rust/dist/PlotTracer-<version>-x86_64.AppImage
#
#   rust/packaging/build-appimage.sh [version]
#
# It starts on glibc 2.35 or newer (Ubuntu 22.04): see build-program.sh. The graphics and window libraries are the system's own.
set -euo pipefail
umask 022
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cd "$root/rust"
version=${1:-3.0.0-rc.1.dev$(date +%Y%m%d.%H%M)}

# the part of an AppImage that opens it: the AppImage project's own (MIT), which needs no libfuse2
runtime=$HOME/.cache/plottracer-appimage/runtime-x86_64
sum=617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46
if ! echo "$sum  $runtime" | sha256sum -c --quiet 2>/dev/null; then
  mkdir -p "$(dirname "$runtime")"
  curl -fsSL -o "$runtime" https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64
  echo "$sum  $runtime" | sha256sum -c --quiet || { echo "the AppImage runtime is not the one this script knows: check it, then change sum" >&2; exit 1; }
fi

dir=$root/rust/dist/AppDir
rm -rf "$dir"
lib=$dir/usr/lib/plottracer
mkdir -p "$lib/models"
"$here/build-program.sh" "$lib/plottracer"
(cd "$root/rust/models" && git ls-files NOTICE ocr-model figtype-model figdet-model) | while read -r f; do
  install -D -m 644 "$root/rust/models/$f" "$lib/models/$f"
done
ln -s usr/lib/plottracer/plottracer "$dir/AppRun"
install -m 644 "$here/io.katalystnord.plottracer.desktop" "$dir/io.katalystnord.plottracer.desktop"
install -m 644 "$root/build/icon.svg" "$dir/plottracer.svg"
ln -s plottracer.svg "$dir/.DirIcon"
doc=$dir/usr/share/doc/plottracer
install -D -m 644 "$root/LICENSE" "$doc/copyright"
install -m 644 "$root/rust/NOTICE" "$doc/NOTICE"
install -m 644 "$root/icons/NOTICE" "$doc/NOTICE.icons"

out=$root/rust/dist/PlotTracer-$version-x86_64.AppImage
rm -f "$out.squashfs"
mksquashfs "$dir" "$out.squashfs" -root-owned -noappend -comp zstd -no-progress -quiet
cat "$runtime" "$out.squashfs" > "$out"
chmod 755 "$out"
rm -rf "$out.squashfs" "$dir"
ls -lh "$out"
