#!/usr/bin/env bash
# Builds the Rust app as one file that runs without installing: rust/dist/PlotTracer-rust-<version>-x86_64.AppImage
#
#   rust/packaging/build-appimage.sh [version]
#
# It is made to start on glibc 2.35 or newer (Ubuntu 22.04), whatever it is built on: oldlibc.c holds the calls that
# would ask for more, the C++ library is linked in, and the script refuses to finish if anything newer is still asked for.
# The graphics and window libraries are the system's own.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cd "$root/rust"
version=${1:-0.1.0-$(date +%Y%m%d.%H%M)}
newest=2.35

# the part of an AppImage that opens it: the AppImage project's own (MIT), which needs no libfuse2
runtime=$HOME/.cache/plottracer-appimage/runtime-x86_64
sum=617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46
if ! echo "$sum  $runtime" | sha256sum -c --quiet 2>/dev/null; then
  mkdir -p "$(dirname "$runtime")"
  curl -fsSL -o "$runtime" https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64
  echo "$sum  $runtime" | sha256sum -c --quiet || { echo "the AppImage runtime is not the one this script knows: check it, then change sum" >&2; exit 1; }
fi

link=$root/rust/target/appimage-link
rm -rf "$link" && mkdir -p "$link"
gcc -O2 -fno-builtin -c "$here/oldlibc.c" -o "$link/oldlibc.o"
ln -s "$(gcc -print-file-name=libstdc++.a)" "$link/libstdc++.a"   # alone in its folder, so -lstdc++ finds this one
args=(-L "native=$link" -C "link-arg=$link/oldlibc.o")
for f in acosf asinf log10f sinhf coshf acoshf atanhf atan2f remainderf __isoc23_strtol __isoc23_strtoul __isoc23_strtoll __isoc23_strtoull \
  pidfd_spawnp pidfd_getpid; do   # the last two: Rust's library does without them where they are missing
  args+=(-C "link-arg=-Wl,--wrap=$f")
done
CARGO_INCREMENTAL=0 "$root/rust/capped" cargo rustc --release -p plottracer-app --bin plottracer -- "${args[@]}"

dir=$root/rust/dist/AppDir
rm -rf "$dir"
lib=$dir/usr/lib/plottracer-rust
mkdir -p "$lib/models"
install -m 755 target/release/plottracer "$lib/plottracer-rust"
strip "$lib/plottracer-rust"
too_new=$(objdump -p "$lib/plottracer-rust" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | awk -F_ '{print $2}' | while read -r v; do
  [ "$(printf '%s\n%s\n' "$v" "$newest" | sort -V | tail -1)" = "$newest" ] || echo "$v"; done)
if [ -n "$too_new" ] || objdump -p "$lib/plottracer-rust" | grep -q 'NEEDED.*libstdc++'; then
  echo "the program asks for more than glibc $newest: ${too_new:-the C++ library}" >&2; exit 1
fi
(cd "$root/ui" && git ls-files ocr-model figtype-model figdet-model figdet-model-card.md; echo figdet-model/detector.onnx) | sort -u | while read -r f; do
  install -D -m 644 "$root/ui/$f" "$lib/models/$f"
done
ln -s usr/lib/plottracer-rust/plottracer-rust "$dir/AppRun"
install -m 644 "$here/plottracer-rust.desktop" "$dir/plottracer-rust.desktop"
install -m 644 "$root/build/icon.svg" "$dir/plottracer-rust.svg"
ln -s plottracer-rust.svg "$dir/.DirIcon"
doc=$dir/usr/share/doc/plottracer-rust
install -D -m 644 "$root/LICENSE" "$doc/copyright"
install -m 644 "$root/rust/NOTICE" "$doc/NOTICE"
install -m 644 "$root/icons/NOTICE" "$doc/NOTICE.icons"

out=$root/rust/dist/PlotTracer-rust-$version-x86_64.AppImage
rm -f "$out.squashfs"
mksquashfs "$dir" "$out.squashfs" -root-owned -noappend -comp zstd -no-progress -quiet
cat "$runtime" "$out.squashfs" > "$out"
chmod 755 "$out"
rm -rf "$out.squashfs" "$dir"
ls -lh "$out"
