#!/usr/bin/env bash
# Makes the model files here from the originals in plottracer-ts (its `npm run models` fetches the detector), a third of
# their size. PLOTTRACER_TS names its folder; without it, the one beside this repository.
#
#   PYTHON=/path/to/python rust/models/build.sh      (needs onnx 1.24 and numpy)
#
# The detector and the two graph-type models keep their weights in 8 bits; the text reader's are 16-bit floats, because
# in 8 bits it read other words. Measured on 887 published charts: NOTICE.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
ui=${PLOTTRACER_TS:-$here/../../../plottracer-ts}/ui
pack() { "${PYTHON:-python3}" "$here/tools/pack.py" "$ui/$1" "$here/$1" "$2"; }
mkdir -p "$here"/{figdet-model,figtype-model,ocr-model}
pack figdet-model/detector.onnx w8
pack figtype-model/docling.onnx w8
# our own graph-type model is not today's app's: OWN is the one plottracer-ref research/v3.0-graph-types trains
[ -z "${OWN:-}" ] || "${PYTHON:-python3}" "$here/tools/pack.py" "$OWN" "$here/figtype-model/own.onnx" w8
pack ocr-model/det.onnx f16
pack ocr-model/rec.onnx f16
cp "$ui/figdet-model-card.md" "$here/figdet-model/MODEL-CARD.md"
cp "$ui"/figtype-model/LICENSE "$here/figtype-model/"
cp -r "$ui"/ocr-model/{LICENSE,NOTICE,rec-chars.json,onnxruntime} "$here/ocr-model/"
