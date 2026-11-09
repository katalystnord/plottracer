#!/usr/bin/env node
// A real agent drives PlotTracer through its MCP server, end to end, and the result is scored against a truth file
// (v2.8, docs/v2.8-mcp-cases.md; David 2026-11-09: "an external agent ... to really use plottracer as a tool for
// extracting data").
//
// The agent is any OpenAI-compatible chat endpoint with tool calling (a local llama.cpp model such as Saluki, by
// default). It is given the MCP tool list and one task in a user's words, nothing else. This script plays the person at
// the machine: it presses Calibrate when, and only when, the agent strip asks for it (gate 4), and changes nothing.
//
//   npm run ui:build
//   DISPLAY=:99 node tools/agent-drive/drive.mjs --figure samples/xy-multiseries-modulus.png \
//     [--truth samples/xy-multiseries-modulus.truth.json] [--base http://localhost:8080/v1] [--model saluki] \
//     [--turns 40] [--out <dir>] [--no-think] [--autonomous]
//
// --autonomous (A24): Settings ▸ Agents ▸ Agents may calibrate without me is switched on, and nothing on screen is
// clicked after Settings; the agent is told no one is at the machine.
//
// Writes <out>/transcript.jsonl (every message and tool call), <out>/result.json (the score) and prints a summary.
import { _electron as electron } from 'playwright-core';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
/* global window -- inside page.evaluate, which runs in the app's window */
import { fileURLToPath } from 'node:url';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const arg = (name, dflt) => {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 && process.argv[i + 1] && !process.argv[i + 1].startsWith('--') ? process.argv[i + 1] : dflt;
};
const flag = (name) => process.argv.includes(`--${name}`);

const figure = path.resolve(arg('figure', path.join(REPO, 'samples', 'xy-multiseries-modulus.png')));
const truthPath = arg('truth', figure.replace(/\.png$/, '.truth.json'));
const base = arg('base', 'http://localhost:8080/v1');
const model = arg('model', 'saluki');
const maxTurns = Number(arg('turns', '40'));
const think = !flag('no-think');
// v2.8 A24: Agents may calibrate without me on, and no person at all
const autonomous = flag('autonomous');
const out = path.resolve(arg('out', fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-drive-'))));
fs.mkdirSync(out, { recursive: true });
const figName = path.basename(figure);

const transcript = fs.createWriteStream(path.join(out, 'transcript.jsonl'));
const log = (o) => transcript.write(`${JSON.stringify({ t: Date.now(), ...o })}\n`);
const say = (s) => console.log(`[drive] ${s}`);

// ── the app, with agents on and the folder chosen, as a user sets it up in Settings ──────────────────────────────
const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-folder-'));
fs.copyFileSync(figure, path.join(folder, figName));
const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-user-'));
const app = await electron.launch({
  args: ['--ozone-platform=x11', `--user-data-dir=${userData}`, path.join(REPO, 'ui/electron-dev.cjs'), '--built'],
  cwd: REPO,
  timeout: 30000,
  env: { ...process.env, WPD_E2E: '1' },
});
const page = await app.firstWindow();
await page.getByTestId('settings-trigger').waitFor({ timeout: 30000 });
await page.getByTestId('settings-trigger').click();
await page.getByTestId('settings-panel').waitFor({ state: 'visible' });
await page.getByTestId('setting-agentsEnabled').check();
await page.getByTestId('setting-agents-address').waitFor({ state: 'visible', timeout: 10000 });
if (autonomous) await page.getByTestId('setting-agentMayCalibrate').check();
const url = (await page.getByTestId('setting-agents-address').innerText()).trim();
const token = /Bearer ([0-9a-f]+)/.exec(await page.getByTestId('setting-agents-config').innerText())[1];
await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, folder);
await page.getByTestId('setting-agentFolder-choose').click();
await page.waitForTimeout(300);
// the way a user leaves a card: a click outside it, beside the panel wherever this window puts it
{
  const b = await page.getByTestId('settings-panel').boundingBox();
  const vw = await page.evaluate(() => [window.innerWidth, window.innerHeight]);
  const x = b && b.x > vw[0] / 2 ? Math.max(5, b.x - 200) : Math.min(vw[0] - 5, (b ? b.x + b.width : 0) + 200);
  await page.mouse.click(x, vw[1] / 2);
}
await page.getByTestId('settings-panel').waitFor({ state: 'detached', timeout: 10000 });
say(`PlotTracer is up; agents on at ${url}, folder ${folder}`);

// ── the person: presses Calibrate when the strip asks, and only then ───────────────────────────────────────────
let approvals = 0;
let stopPerson = false;
const person = (async () => {
  while (!stopPerson && !autonomous) {
    const w = await page.getByTestId('agent-strip-waiting').innerText({ timeout: 200 }).catch(() => '');
    if (/Check them, and press Calibrate/.test(w) && (await page.getByTestId('run-calibration').isVisible().catch(() => false))) {
      await page.getByTestId('run-calibration').click();
      approvals++;
      say('the person checked nothing and pressed Calibrate, as the strip asked');
      log({ person: 'pressed Calibrate', strip: w });
    }
    await page.waitForTimeout(500);
  }
})();

// ── MCP over HTTP, as any client speaks it ──────────────────────────────────────────────────────────────────────
let mcpSession = null;
let rpcId = 1;
async function rpc(method, params) {
  const res = await fetch(url, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      accept: 'application/json, text/event-stream',
      authorization: `Bearer ${token}`,
      ...(mcpSession ? { 'mcp-session-id': mcpSession } : {}),
    },
    body: JSON.stringify({ jsonrpc: '2.0', id: rpcId++, method, params }),
  });
  if (!mcpSession) mcpSession = res.headers.get('mcp-session-id');
  const j = await res.json();
  if (j.error) throw new Error(`${method}: ${j.error.message}`);
  return j.result;
}
await rpc('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: `agent-drive (${model})`, version: '1' } });
const { tools } = await rpc('tools/list', {});
const callTool = (name, args) => rpc('tools/call', { name, arguments: args ?? {} });

// ── the agent ───────────────────────────────────────────────────────────────────────────────────────────────────
const task =
  `Please extract the data of every series in the figure ${figName} using PlotTracer (it is in the folder PlotTracer ` +
  (autonomous
    ? 'lets you open), and give me the values as CSV. Nobody is at the machine, so do it on your own.'
    : 'lets you open), and give me the values as CSV. I am at the machine and will check and approve anything you ask me to.');
const messages = [
  { role: 'system', content: 'You are an assistant with access to PlotTracer, a desktop app for extracting data from figures, through tools. Use the tools to do the task. When you are done, answer the user with the result.' },
  { role: 'user', content: task },
];
log({ task, model, base, tools: tools.map((t) => t.name) });
const fnTools = tools.map((t) => ({ type: 'function', function: { name: t.name, description: t.description, parameters: t.inputSchema } }));

let turns = 0;
let calls = 0;
let finalAnswer = null;
const started = Date.now();
while (turns < maxTurns) {
  turns++;
  // only the latest picture stays in the context; earlier ones become a note, so a small context lasts the job
  for (const m of messages.slice(0, -1)) {
    if (m.role === 'user' && Array.isArray(m.content)) m.content = m.content.filter((c) => c.type !== 'image_url').concat([{ type: 'text', text: '(picture shown earlier)' }]);
  }
  const body = { model, messages, tools: fnTools, temperature: 0.3, max_tokens: 8192, chat_template_kwargs: { enable_thinking: think } };
  const res = await fetch(`${base}/chat/completions`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
  if (!res.ok) {
    say(`the model endpoint answered ${res.status}: ${(await res.text()).slice(0, 400)}`);
    break;
  }
  const j = await res.json();
  const msg = j.choices[0].message;
  log({ turn: turns, assistant: msg, usage: j.usage });
  messages.push({ role: 'assistant', content: msg.content ?? '', ...(msg.tool_calls?.length ? { tool_calls: msg.tool_calls } : {}) });
  if (!msg.tool_calls?.length) {
    finalAnswer = msg.content ?? '';
    break;
  }
  const pictures = [];
  for (const tc of msg.tool_calls) {
    calls++;
    let args;
    try { args = tc.function.arguments ? JSON.parse(tc.function.arguments) : {}; } catch { args = {}; }
    let r;
    try { r = await callTool(tc.function.name, args); } catch (e) { r = { isError: true, content: [{ type: 'text', text: String(e.message ?? e) }] }; }
    const text = r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n');
    for (const c of r.content) if (c.type === 'image') pictures.push({ type: 'image_url', image_url: { url: `data:${c.mimeType};base64,${c.data}` } });
    say(`${tc.function.name}(${JSON.stringify(args).slice(0, 120)}) -> ${r.isError ? 'REFUSED: ' : ''}${text.split('\n')[0].slice(0, 160)}`);
    log({ call: tc.function.name, args, isError: !!r.isError, text, pictures: r.content.filter((c) => c.type === 'image').length });
    messages.push({ role: 'tool', tool_call_id: tc.id, content: text || '(no text)' });
  }
  if (pictures.length) messages.push({ role: 'user', content: [{ type: 'text', text: 'The picture(s) the tool returned:' }, ...pictures.slice(-1)] });
}
const minutes = (Date.now() - started) / 60000;
stopPerson = true;
await person;

// ── the score: each truth point against the agent's series of the same name, read through the server ───────────
const result = { model, figure: figName, autonomous, turns, calls, approvals, minutes: +minutes.toFixed(1), finished: finalAnswer !== null, series: [] };
if (fs.existsSync(truthPath)) {
  const truth = JSON.parse(fs.readFileSync(truthPath, 'utf8'));
  const ys = truth.series.flatMap((s) => s.points.map((p) => p.y));
  const span = (truth.axes?.y?.max ?? Math.max(...ys)) - (truth.axes?.y?.min ?? Math.min(0, ...ys)) || 1;
  for (const s of truth.series) {
    const listed = await callTool('list_points', { series: s.name, count: 100000 });
    const t = listed.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n');
    if (listed.isError) {
      result.series.push({ name: s.name, found: false });
      continue;
    }
    const pts = [...t.matchAll(/→ \(([-\d.e]+), ([-\d.e]+)\)/g)].map((m) => [Number(m[1]), Number(m[2])]);
    const errs = s.points.map((q) => {
      if (!pts.length) return Infinity;
      const near = pts.reduce((b, p) => (Math.abs(p[0] - q.x) < Math.abs(b[0] - q.x) ? p : b));
      return Math.abs(near[1] - q.y) / span;
    });
    result.series.push({ name: s.name, found: true, points: pts.length, maxErrorPctOfSpan: +(100 * Math.max(...errs)).toFixed(2), meanErrorPctOfSpan: +((100 * errs.reduce((a, b) => a + b, 0)) / errs.length).toFixed(2) });
  }
}
result.finalAnswer = finalAnswer;
fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 2));
say(`done in ${result.minutes} min, ${turns} turns, ${calls} tool calls, Calibrate pressed ${approvals} time(s), finished: ${result.finished}`);
for (const s of result.series) say(s.found ? `${s.name}: ${s.points} points, max error ${s.maxErrorPctOfSpan}% of the Y span, mean ${s.meanErrorPctOfSpan}%` : `${s.name}: no series of that name`);
say(`transcript and result in ${out}`);
transcript.end();
// ⚑ bounded: on the first drive app.close() never came back and the script sat for half an hour after its result
await Promise.race([app.close(), new Promise((r) => setTimeout(r, 10000))]);
process.exit(0);
