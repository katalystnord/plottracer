// The benchmark harness (plottracer-benchmarks/harness/score.mjs) on the Rust engine, in three steps:
//
//   CALLS=calls.jsonl node harness/score.mjs --engine .../engine-shim ...      writes down what it asks for
//   answer_calls calls.jsonl > answers.jsonl                                   (crates/plottracer-app/examples)
//   ANSWERS=answers.jsonl node harness/score.mjs --engine .../engine-shim ...  scores the Rust answers
//
// It asks the same things in the same order whatever it is told, which the second run checks.
import { appendFileSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { Buffer } from 'node:buffer';
import path from 'node:path';
import process from 'node:process';

const dir = path.resolve(process.argv[process.argv.indexOf('--rgba') + 1]);
const { CALLS, ANSWERS } = process.env;
if (!CALLS === !ANSWERS) throw new Error('set CALLS or ANSWERS');
if (CALLS) writeFileSync(CALLS, '');
const answers = ANSWERS ? readFileSync(ANSWERS, 'utf8').trim().split('\n') : [];
let asked = 0;

const files = readdirSync(dir).filter((f) => f.endsWith('.rgba')).sort();
let at = 0;
let last = null;
/** The picture's file: the harness goes through them in order and hands over only the pixels. */
function fileOf(data) {
  if (data !== last) {
    const same = (f) => {
      const b = readFileSync(path.join(dir, f)).subarray(8);
      return b.length === data.length && Buffer.compare(b, Buffer.from(data.buffer, data.byteOffset, data.length)) === 0;
    };
    while (at < files.length && !same(files[at])) at++;
    if (at === files.length) throw new Error('a picture that is not in ' + dir);
    last = data;
  }
  return path.join(dir, files[at]);
}

export function ask(what, data, call) {
  if (CALLS) {
    appendFileSync(CALLS, JSON.stringify({ what, file: fileOf(data), ...call }) + '\n');
    return { error: 'written down' };
  }
  const a = JSON.parse(answers[asked++]);
  if (a.what !== what || JSON.stringify(a.target) !== JSON.stringify(call.target)) throw new Error(`answer ${asked} is to another question`);
  return a.answer;
}
