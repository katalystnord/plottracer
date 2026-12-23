/* global process */
// Types and comments off, one .js per file: `git ls-files ... | node tools/cleanroom-review/strip.cjs <out> <root>`
'use strict';
const fs = require('fs');
const path = require('path');
const ts = require('typescript');

const [, , out, root] = process.argv;
for (const f of fs.readFileSync(0, 'utf8').split('\n').filter(Boolean)) {
  const t = fs.readFileSync(path.join(root, f), 'utf8');
  const js = /\.tsx?$/.test(f)
    ? ts.transpileModule(t, {
        compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext, jsx: ts.JsxEmit.React, removeComments: true },
        fileName: f,
      }).outputText
    : t;
  fs.writeFileSync(path.join(out, f.replace(/\//g, '__') + '.js'), js);
}
