#!/usr/bin/env bash
# Builds the Mac app and its disk image, on a Mac: packaging/build-mac.sh [version]
# For Apple chips, on either kind of Mac. Result: dist/plottracer_<version>_arm64.dmg
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
cd "$root"
version=${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
# what Help and --version say
export PLOTTRACER_VERSION=$version
target=aarch64-apple-darwin
export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-13.4}
cargo build --release -p plottracer-app --bin plottracer --target $target
stage=$root/dist/mac
app=$stage/PlotTracer.app/Contents
rm -rf "$stage" && mkdir -p "$app/MacOS" "$app/Resources/models"
cp target/$target/release/plottracer "$app/MacOS/plottracer" && strip -x "$app/MacOS/plottracer"
(cd models && git ls-files NOTICE ocr-model figtype-model figdet-model marker-model) | while read -r f; do
  mkdir -p "$app/Resources/models/$(dirname "$f")" && cp "models/$f" "$app/Resources/models/$f"
done
cp "$root/LICENSE" "$app/Resources/LICENSE.txt"; cp "$root/NOTICE" "$app/Resources/NOTICE.txt"; cp "$root/icons/NOTICE" "$app/Resources/NOTICE-icons.txt"
set=$stage/icon.iconset && mkdir "$set"
for n in 16 32 128 256 512; do
  sips -z $n $n "$root/build/icons/512x512.png" --out "$set/icon_${n}x$n.png" >/dev/null
  [ $n = 512 ] || sips -z $((n * 2)) $((n * 2)) "$root/build/icons/512x512.png" --out "$set/icon_${n}x$n@2x.png" >/dev/null
done
iconutil -c icns "$set" -o "$app/Resources/plottracer.icns" && rm -rf "$set"
cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>PlotTracer</string>
  <key>CFBundleDisplayName</key><string>PlotTracer</string>
  <key>CFBundleIdentifier</key><string>io.katalystnord.plottracer</string>
  <key>CFBundleExecutable</key><string>plottracer</string>
  <key>CFBundleIconFile</key><string>plottracer</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version%%-*}</string>
  <key>CFBundleVersion</key><string>${version%%-*}</string>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.education</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
# Apple chips run nothing unsigned: signed for this file alone, without a developer account
codesign --force --deep --sign - "$stage/PlotTracer.app"
ln -s /Applications "$stage/Applications"
out=$root/dist/plottracer_${version}_arm64.dmg
rm -f "$out" && hdiutil create -volname PlotTracer -srcfolder "$stage" -format UDZO "$out"
ls -lh "$out"
