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
//     [--turns 40] [--out <dir>] [--no-think] [--autonomous] [--may-save] [--serve]
//
// --autonomous (A24): Settings ▸ Agents ▸ Agents may calibrate without me is switched on, and nothing on screen is
// clicked after Settings; the agent is told no one is at the machine.
// --may-save: Settings ▸ Agents ▸ Agents may save into the folder is switched on, so export's save_as writes (A25).
// --serve: no agent is run. The app is set up the same way, the person plays as above (unless --autonomous), the configuration a client needs is written to
// <out>/mcp.json (the mcpServers block Settings shows, which Claude Code and Pi read) and <out>/crush.json (Crush
// reads the same entry under "mcp"), and the app stays up until this script is stopped, so a real client can be
// pointed at it.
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
const maySave = flag('may-save');
const serve = flag('serve');
// the default folder is made only when --out is not given
const out = path.resolve(arg('out', '') || fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-drive-')));
fs.mkdirSync(out, { recursive: true });
const figName = path.basename(figure);

const transcript = fs.createWriteStream(path.join(out, 'transcript.jsonl'));
const log = (o) => transcript.write(`${JSON.stringify({ t: Date.now(), ...o })}\n`);
const say = (s) => console.log(`[drive] ${s}`);

// ── the app, with agents on and the folder chosen, as a user sets it up in Settings ──────────────────────────────
const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-folder-'));
fs.copyFileSync(figure, path.join(folder, figName));
const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-user-'));
// The figure folder and the profile go when the script ends (David, 2026-11-29: clean up after ourselves); what
// the agent saved into the folder is kept with the transcript first.
const tidy = () => {
  const saved = fs.readdirSync(folder).filter((f) => f !== figName);
  if (saved.length) fs.mkdirSync(path.join(out, 'saved'), { recursive: true });
  for (const f of saved) fs.cpSync(path.join(folder, f), path.join(out, 'saved', f), { recursive: true });
  for (const d of [folder, userData]) fs.rmSync(d, { recursive: true, force: true });
};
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
// a pipeline has no one to approve rounds either: turning the switch on starts agents Automatic (David, 2026-11-27)
if (autonomous) await page.getByTestId('setting-agentMayCalibrate').check();
if (maySave) await page.getByTestId('setting-agentMaySave').check();
const url = (await page.getByTestId('setting-agents-address').innerText()).trim();
const configText = await page.getByTestId('setting-agents-config').innerText();
const token = /Bearer ([0-9a-f]+)/.exec(configText)[1];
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
let rounds = 0;
let stopPerson = false;
const person = (async () => {
  while (!stopPerson && !autonomous) {
    const w = await page.getByTestId('agent-strip-waiting').innerText({ timeout: 200 }).catch(() => '');
    if (/Check them, and press Calibrate/.test(w) && (await page.getByTestId('run-calibration').isVisible().catch(() => false))) {
      // the app may close under this click when the script stops: that ends the loop, never the script before it tidies
      if (!(await page.getByTestId('run-calibration').click().then(() => true, () => false))) break;
      approvals++;
      say('the person checked nothing and pressed Calibrate, as the strip asked');
      log({ person: 'pressed Calibrate', strip: w });
    }
    // a round of steps done (M14, In rounds): the person lets it go on, as they approve the calibration
    if (await page.getByTestId('agent-approve').isVisible().catch(() => false)) {
      await page.getByTestId('agent-approve').click().catch(() => undefined);
      rounds++;
      log({ person: 'pressed Approve and continue' });
    }
    // the app may close under this wait when the script stops; that ends the loop, never the script
    await page.waitForTimeout(500).catch(() => { stopPerson = true; });
  }
})();

if (serve) {
  // exactly what Settings shows the user to copy
  const config = JSON.parse(configText);
  fs.writeFileSync(path.join(out, 'mcp.json'), JSON.stringify(config, null, 2));
  fs.writeFileSync(path.join(out, 'crush.json'), JSON.stringify({ mcp: config.mcpServers }, null, 2));
  say(`serving; client configuration in ${out}/mcp.json and ${out}/crush.json. Stop this script to close the app.`);
  // the person plays here too, so an outside client (Claude Code, Pi) meets the same Calibrate and rounds an agent run here does
  say(autonomous ? 'no person at the machine' : 'the person presses Calibrate and approves rounds when the strip asks');
  const stop = async () => {
    stopPerson = true;
    log({ person: { calibratePresses: approvals, roundsApproved: rounds } });
    say(`the person pressed Calibrate ${approvals} time(s) and approved ${rounds} round(s)`);
    await Promise.race([app.close(), new Promise((r) => setTimeout(r, 10000))]);
    tidy();
    process.exit(0);
  };
  process.on('SIGINT', stop);
  process.on('SIGTERM', stop);
  await new Promise(() => {});
}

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
let replies = 0;
let approvalsTold = 0;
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
    // the person answers what they can: that they pressed Calibrate, when they did since the agent last heard from
    // them (an agent that asks in words and stops would otherwise end the drive with the figure calibrated)
    if (!autonomous && approvals > approvalsTold && replies < 2) {
      approvalsTold = approvals;
      replies++;
      messages.push({ role: 'user', content: 'I have pressed Calibrate. Please go on.' });
      log({ person: 'replied', text: 'I have pressed Calibrate. Please go on.' });
      say('the person replied that they pressed Calibrate');
      continue;
    }
    finalAnswer = msg.content ?? '';
    break;
  }
  const pictures = [];
  // a call made after the press answers from the calibrated figure, so the agent has heard of it (a picture does not
  // say whether the figure is calibrated)
  const pressedBefore = approvals;
  if (msg.tool_calls.some((tc) => tc.function.name !== 'view_figure')) approvalsTold = pressedBefore;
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

// ── the score: each truth series against the agent's series of the same name (or, when the names differ, the one in
// the same place), read through the server as any client would ──────────────────────────────────────────────────
const result = { model, figure: figName, autonomous, turns, calls, approvals, rounds, minutes: +minutes.toFixed(1), finished: finalAnswer !== null, series: [] };
const textOf = (r) => r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n');
if (fs.existsSync(truthPath)) {
  const truth = JSON.parse(fs.readFileSync(truthPath, 'utf8'));
  const names = [...textOf(await callTool('get_state', {})).matchAll(/^\s*\[(\d+)\] "([^"]*)"/gm)].map((m) => m[2]);
  const pick = (name, k) => (names.includes(name) ? name : names.length === truth.series.length ? names[k] : null);
  const kinds = new Set((truth.series ?? []).flatMap((x) => x.points.flatMap((q) => Object.keys(q))));
  if (kinds.has('x') && kinds.has('y')) {
    // a curve or scattered points: the nearest point in x
    const ys = truth.series.flatMap((x) => x.points.map((q) => q.y));
    const span = (truth.axes?.y?.max ?? Math.max(...ys)) - (truth.axes?.y?.min ?? Math.min(0, ...ys)) || 1;
    for (const [k, x] of truth.series.entries()) {
      const as = pick(x.name, k);
      const listed = as === null ? null : await callTool('list_points', { series: as, count: 100000 });
      if (!listed || listed.isError) { result.series.push({ name: x.name, found: false }); continue; }
      const pts = [...textOf(listed).matchAll(/→ \(([-\d.e]+), ([-\d.e]+)/g)].map((m) => [Number(m[1]), Number(m[2])]);
      const errs = x.points.map((q) => {
        if (!pts.length) return Infinity;
        const near = pts.reduce((b, p) => (Math.abs(p[0] - q.x) < Math.abs(b[0] - q.x) ? p : b));
        return Math.abs(near[1] - q.y) / span;
      });
      result.series.push({ name: x.name, as, found: true, points: pts.length, maxErrorPctOfSpan: +(100 * Math.max(...errs)).toFixed(2), meanErrorPctOfSpan: +((100 * errs.reduce((a, b) => a + b, 0)) / errs.length).toFixed(2) });
    }
  } else if (kinds.has('value') && !kinds.has('axis') && !kinds.has('time')) {
    // one value per category or bin (bar, stacked bar, histogram, Line), in order along the axis: the record's Value
    // column, as the CSV export writes it
    const csv = (await callTool('export', { format: 'csv' })).content.filter((c) => c.type === 'text').map((c) => c.text)[1] ?? '';
    const sections = new Map();
    for (const block of csv.trim().split(/\n\s*\n/)) {
      const lines = block.split('\n');
      const head = lines.findIndex((l) => /(^|,)value(,|$)/i.test(l));
      if (head < 0) continue;
      const col = lines[head].split(',').findIndex((h) => /^value$/i.test(h.trim()));
      sections.set(head > 0 ? lines[0].trim() : names[sections.size] ?? '', lines.slice(head + 1).map((l) => Number(l.split(',')[col])));
    }
    const ys = truth.series.flatMap((x) => x.points.map((q) => q.value));
    const span = (truth.axes?.y?.max ?? Math.max(...ys)) - (truth.axes?.y?.min ?? Math.min(0, ...ys)) || 1;
    for (const [k, x] of truth.series.entries()) {
      const as = sections.has(x.name) ? x.name : sections.size === truth.series.length ? [...sections.keys()][k] : null;
      const got = as === null ? null : sections.get(as);
      if (!got) { result.series.push({ name: x.name, found: false }); continue; }
      const errs = x.points.map((q, i) => (Number.isFinite(got[i]) ? Math.abs(got[i] - q.value) / span : Infinity));
      result.series.push({ name: x.name, as, found: true, points: got.length, expected: x.points.length, maxErrorPctOfSpan: +(100 * Math.max(...errs)).toFixed(2), meanErrorPctOfSpan: +((100 * errs.reduce((a, b) => a + b, 0)) / errs.length).toFixed(2) });
    }
  } else {
    result.notScored = `this script scores x/y and one-value-per-category records; ${truth.graphType ?? 'this'} is read from the transcript`;
  }
}
result.finalAnswer = finalAnswer;
fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 2));
say(`done in ${result.minutes} min, ${turns} turns, ${calls} tool calls, Calibrate pressed ${approvals} time(s), rounds approved ${rounds}, finished: ${result.finished}`);
if (result.notScored) say(`not scored: ${result.notScored}`);
for (const s of result.series) say(s.found ? `${s.name}${s.as && s.as !== s.name ? ` (as "${s.as}")` : ''}: ${s.points}${s.expected ? ` of ${s.expected}` : ''} points, max error ${s.maxErrorPctOfSpan}% of the Y span, mean ${s.meanErrorPctOfSpan}%` : `${s.name}: no series of that name`);
say(`transcript and result in ${out}`);
transcript.end();
// ⚑ bounded: on the first drive app.close() never came back and the script sat for half an hour after its result
await Promise.race([app.close(), new Promise((r) => setTimeout(r, 10000))]);
tidy();
process.exit(0);
