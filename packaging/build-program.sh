#!/usr/bin/env bash
# Builds the program both packages hold, stripped, into the file named: packaging/build-program.sh FILE
# and puts beside it libwebgpu_dawn.so, which it opens by itself when it tries a graphics card (it runs without it).
#
# It is made to start on glibc 2.35 or newer (Ubuntu 22.04), whatever it is built on: oldlibc.c holds the calls that
# would ask for more, the C++ library is linked in, and the script refuses to finish if anything newer is still asked for.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
out=$(realpath -m "$1")
newest=2.35
cd "$root"

link=$root/target/old-glibc-link
rm -rf "$link" && mkdir -p "$link"
gcc -O2 -fno-builtin -c "$here/oldlibc.c" -o "$link/oldlibc.o"
ln -s "$(gcc -print-file-name=libstdc++.a)" "$link/libstdc++.a"   # alone in its folder, so -lstdc++ finds this one
# an AppImage has libraries of its own beside the program; the old kind of path holds for what those ask for too
args=(-L "native=$link" -C "link-arg=$link/oldlibc.o" -C "link-arg=-Wl,--disable-new-dtags,-rpath,\$ORIGIN")
for f in acosf asinf log10f sinhf coshf acoshf atanhf atan2f remainderf __isoc23_strtol __isoc23_strtoul __isoc23_strtoll __isoc23_strtoull \
  pidfd_spawnp pidfd_getpid; do   # the last two: Rust's library does without them where they are missing
  args+=(-C "link-arg=-Wl,--wrap=$f")
done
CARGO_INCREMENTAL=0 "$root/capped" cargo rustc --release -p plottracer-app --bin plottracer -- "${args[@]}"

install -m 755 target/release/plottracer "$out"
strip "$out"
install -m 644 "$(realpath target/release/libwebgpu_dawn.so)" "$(dirname "$out")/libwebgpu_dawn.so"
strip --strip-unneeded "$(dirname "$out")/libwebgpu_dawn.so"
if objdump -p "$out" | grep 'NEEDED.*dawn' >/dev/null; then
  echo "the program is linked with libwebgpu_dawn: a call is missing from plottracer-models/src/dawn.rs" >&2; exit 1
fi
too_new=$(objdump -p "$out" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | awk -F_ '{print $2}' | while read -r v; do
  [ "$(printf '%s\n%s\n' "$v" "$newest" | sort -V | tail -1)" = "$newest" ] || echo "$v"; done)
if [ -n "$too_new" ] || objdump -p "$out" | grep 'NEEDED.*libstdc++' >/dev/null; then
  echo "the program asks for more than glibc $newest: ${too_new:-the C++ library}" >&2; exit 1
fi
