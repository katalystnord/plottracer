#!/usr/bin/env bash
# On a bare Debian or Ubuntu, as root: PlotTracer 2.9.8, then the package given over it, started with 2.9's settings.
#   packaging/tests/deb-upgrade.sh plottracer_2.9.8_amd64.deb new.deb
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
export DEBIAN_FRONTEND=noninteractive
apt-get install -yq xvfb curl mesa-vulkan-drivers libgl1-mesa-dri >/dev/null
apt-get install -yq "$(realpath "$1")" >/dev/null
dpkg-query -W plottracer
"$here/agent-answers.sh" write "$HOME/.config/plottracer"
apt-get install -yq "$(realpath "$2")" >/dev/null
dpkg-query -W plottracer
ldd --version | sed -n 1p
if ldd /usr/lib/plottracer/plottracer | grep 'not found'; then exit 1; fi
Xvfb :7 -screen 0 1280x900x24 >/dev/null 2>&1 & x=$!
sleep 2
DISPLAY=:7 plottracer "$here/../../samples/xy-multiseries-modulus.png" & p=$!
"$here/agent-answers.sh" ask
kill -0 $p
kill $p $x
grep -q '"pointsPerTrace": 321' "$HOME/.config/plottracer/settings.json"
apt-get remove -yq plottracer >/dev/null
test ! -e /usr/lib/plottracer
echo upgraded, started and removed
