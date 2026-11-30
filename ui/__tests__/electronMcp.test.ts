import { afterEach, describe, expect, it } from 'vitest';
import { createRequire } from 'node:module';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import http from 'node:http';

// electron-mcp.cjs is the main-process MCP server (v2.7, docs/v2.8-mcp-cases.md).
// It is plain node `http`, handed its token and its tool handler, so the
// connecting cases run here without launching Electron.
const require = createRequire(import.meta.url);
const { createMcpServer, readOrCreateToken, TOKEN_FILE } = require('../electron-mcp.cjs') as {
  createMcpServer: (opts: {
    token: string;
    version: string;
    onCall: (name: string, args: unknown) => Promise<unknown>;
    listTools: () => Promise<unknown[]>;
    onStatus?: (s: unknown) => void;
  }) => {
    start: (port: number) => Promise<void>;
    stop: () => Promise<void>;
    status: () => { listening: boolean; port: number | null; client: { name: string; since: number } | null; blocked: boolean; error: string | null };
    disconnect: () => void;
    allowReconnect: () => void;
  };
  readOrCreateToken: (dir: string) => string;
  TOKEN_FILE: string;
};

const TOKEN = 'test-token-0123456789';
let server: ReturnType<typeof createMcpServer> | null = null;

afterEach(async () => {
  await server?.stop();
  server = null;
});

async function startServer(onCall: (name: string, args: unknown) => Promise<unknown> = async () => ({ content: [] })) {
  server = createMcpServer({
    token: TOKEN,
    version: '9.9.9',
    onCall,
    listTools: async () => [{ name: 'get_state', description: 'd', inputSchema: { type: 'object', properties: {} } }],
  });
  await server.start(0);
  return server.status().port!;
}

interface RpcReply {
  result: {
    serverInfo: { name: string };
    protocolVersion: string;
    capabilities: { tools?: object };
    instructions: string;
    tools: { name: string }[];
    content: { text: string }[];
  };
}

// node's own http, not fetch: fetch will not let a test set the Host header,
// and the rebinding case is exactly a wrong Host.
function post(port: number, body: unknown, headers: Record<string, string> = {}) {
  const payload = JSON.stringify(body);
  const merged: Record<string, string> = {
    'content-type': 'application/json',
    accept: 'application/json, text/event-stream',
    authorization: `Bearer ${TOKEN}`,
    host: `127.0.0.1:${port}`,
    ...headers,
  };
  for (const k of Object.keys(merged)) if (merged[k] === '') delete merged[k];
  return new Promise<{ status: number; headers: { get: (k: string) => string | null }; text: () => Promise<string>; json: () => Promise<RpcReply> }>(
    (resolve, reject) => {
      const req = http.request({ host: '127.0.0.1', port, path: '/mcp', method: 'POST', headers: merged }, (res) => {
        let data = '';
        res.on('data', (c) => (data += c));
        res.on('end', () =>
          resolve({
            status: res.statusCode ?? 0,
            headers: { get: (k) => (res.headers[k.toLowerCase()] as string | undefined) ?? null },
            text: async () => data,
            json: async () => JSON.parse(data),
          })
        );
      });
      req.on('error', reject);
      req.end(payload);
    }
  );
}

const INIT = {
  jsonrpc: '2.0',
  id: 1,
  method: 'initialize',
  params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'claude-code', version: '1' } },
};

async function connect(port: number): Promise<string> {
  const res = await post(port, INIT);
  expect(res.status).toBe(200);
  const session = res.headers.get('mcp-session-id');
  expect(session).toBeTruthy();
  return session!;
}

describe('PlotTracer as an MCP server - connecting (v2.7, docs/v2.8-mcp-cases.md)', () => {
  it('M1: with agents off, nothing listens', async () => {
    const port = await startServer();
    await server!.stop();
    expect(server!.status().listening).toBe(false);
    await expect(post(port, INIT)).rejects.toThrow();
  });

  it('M2: the server listens on this computer only', async () => {
    await startServer();
    expect(server!.status().listening).toBe(true);
    // the address is checked by the server itself, not assumed from the call
    expect((server as unknown as { address: () => string }).address()).toBe('127.0.0.1');
  });

  it('M2: an agent with the token connects and is told what PlotTracer is', async () => {
    const port = await startServer();
    const res = await post(port, INIT);
    expect(res.status).toBe(200);
    const json = await res.json();
    expect(json.result.serverInfo.name).toBe('plottracer');
    expect(json.result.protocolVersion).toBe('2025-06-18');
    expect(json.result.capabilities.tools).toBeDefined();
    expect(json.result.instructions).toMatch(/calibrat/i);
  });

  it('M2: a connection without the token, or with a wrong one, is refused', async () => {
    const port = await startServer();
    expect((await post(port, INIT, { authorization: '' })).status).toBe(401);
    expect((await post(port, INIT, { authorization: 'Bearer wrong' })).status).toBe(401);
    expect(server!.status().client).toBeNull();
  });

  it('M2: a request from a web page (wrong Origin) is refused', async () => {
    const port = await startServer();
    expect((await post(port, INIT, { origin: 'https://example.com' })).status).toBe(403);
    expect(server!.status().client).toBeNull();
  });

  it('M2: a request addressed to another host name (DNS rebinding) is refused', async () => {
    const port = await startServer();
    expect((await post(port, INIT, { host: `attacker.example:${port}` })).status).toBe(403);
  });

  it('M3: a connected agent is reported by name and since when', async () => {
    const port = await startServer();
    const before = Date.now();
    await connect(port);
    const client = server!.status().client;
    expect(client?.name).toBe('claude-code');
    expect(client!.since).toBeGreaterThanOrEqual(before);
  });

  it('M3: Disconnect ends the session and keeps the agent out until it is let back', async () => {
    const port = await startServer();
    const session = await connect(port);
    server!.disconnect();
    expect(server!.status().client).toBeNull();
    expect(server!.status().blocked).toBe(true);
    const after = await post(port, { jsonrpc: '2.0', id: 2, method: 'tools/list' }, { 'mcp-session-id': session });
    expect(after.status).toBe(404);
    const again = await post(port, INIT);
    expect(again.status).toBe(403);
    expect(await again.text()).toMatch(/disconnected/i);
    server!.allowReconnect();
    await connect(port);
    expect(server!.status().client?.name).toBe('claude-code');
  });

  it('a request without a session, or with an unknown one, is refused', async () => {
    const port = await startServer();
    await connect(port);
    expect((await post(port, { jsonrpc: '2.0', id: 2, method: 'tools/list' })).status).toBe(400);
    expect((await post(port, { jsonrpc: '2.0', id: 2, method: 'tools/list' }, { 'mcp-session-id': 'nope' })).status).toBe(404);
  });

  it('tools/list and tools/call reach the window, and the answer comes back', async () => {
    const calls: [string, unknown][] = [];
    const port = await startServer(async (name, args) => {
      calls.push([name, args]);
      return { content: [{ type: 'text', text: 'Graph type: XY' }] };
    });
    const session = await connect(port);
    const list = await (await post(port, { jsonrpc: '2.0', id: 2, method: 'tools/list' }, { 'mcp-session-id': session })).json();
    expect(list.result.tools.map((t) => t.name)).toEqual(['get_state']);
    const call = await (
      await post(port, { jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name: 'get_state', arguments: { a: 1 } } }, { 'mcp-session-id': session })
    ).json();
    expect(calls).toEqual([['get_state', { a: 1 }]]);
    expect(call.result.content[0]?.text).toBe('Graph type: XY');
  });

  it('a notification is accepted with no answer', async () => {
    const port = await startServer();
    const session = await connect(port);
    const res = await post(port, { jsonrpc: '2.0', method: 'notifications/initialized' }, { 'mcp-session-id': session });
    expect(res.status).toBe(202);
  });

  it('a second, different agent is refused while one is connected', async () => {
    const port = await startServer();
    await connect(port);
    const other = await post(port, { ...INIT, params: { ...INIT.params, clientInfo: { name: 'other-agent', version: '1' } } });
    expect(other.status).toBe(409);
    expect(await other.text()).toMatch(/claude-code/);
  });
});

describe('the agent token', () => {
  it('is made once and kept, so a pasted configuration keeps working', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-mcp-token-'));
    const a = readOrCreateToken(dir);
    expect(a).toMatch(/^[0-9a-f]{48}$/);
    expect(readOrCreateToken(dir)).toBe(a);
    expect(fs.existsSync(path.join(dir, TOKEN_FILE))).toBe(true);
    fs.rmSync(dir, { recursive: true, force: true });
  });
});

describe('the bridge to the window', () => {
  const { registerAgentBridge } = require('../electron-mcp.cjs') as {
    registerAgentBridge: (
      ipcMain: unknown,
      getDir: () => string,
      getMainWindow: () => unknown,
      version: string
    ) => { apply: (s: unknown) => Promise<void>; stop: () => Promise<void>; call: (name: string, args: unknown) => Promise<unknown> };
  };

  function fakes() {
    const on = new Map<string, (e: unknown, msg: unknown) => void>();
    const ipcMain = { on: (ch: string, fn: (e: unknown, msg: unknown) => void) => on.set(ch, fn), handle: () => undefined };
    const sent: { ch: string; msg: { callId: number } }[] = [];
    const win = {
      isDestroyed: () => false,
      webContents: { send: (ch: string, msg: { callId: number }) => sent.push({ ch, msg }), on: () => undefined },
    };
    return { on, ipcMain, sent, win };
  }

  it('a call that arrives before the window is listening is refused at once, with the reason', async () => {
    const f = fakes();
    const bridge = registerAgentBridge(f.ipcMain, () => os.tmpdir(), () => f.win, '9');
    const started = Date.now();
    await expect(bridge.call('get_state', {})).rejects.toThrow(/still starting/);
    expect(Date.now() - started).toBeLessThan(1000);
    expect(f.sent.filter((s) => s.ch === 'agent:call')).toHaveLength(0);
  });

  it('once the window says it is listening, a call reaches it and its answer comes back', async () => {
    const f = fakes();
    const bridge = registerAgentBridge(f.ipcMain, () => os.tmpdir(), () => f.win, '9');
    f.on.get('agent:ready')!({}, undefined);
    const answer = bridge.call('get_state', {});
    const sent = f.sent.find((s) => s.ch === 'agent:call')!;
    f.on.get('agent:result')!({}, { callId: sent.msg.callId, result: { ok: 1 } });
    await expect(answer).resolves.toEqual({ ok: 1 });
  });
});

describe('the folder agents may use (M6, M10)', () => {
  const mcp = require('../electron-mcp.cjs') as {
    resolveInFolder: (folder: unknown, asked: unknown) => { path: string } | { error: string };
    listFolder: (folder: unknown) => { text: string; isError?: boolean };
    saveInFolder: (settings: unknown, name: unknown, content: string) => { path: string } | { error: string };
    registerAgentBridge: (
      ipcMain: unknown,
      getDir: () => string,
      getMainWindow: () => unknown,
      version: string
    ) => { apply: (s: unknown) => Promise<void>; stop: () => Promise<void>; call: (name: string, args: unknown) => Promise<unknown> };
  };

  function folderWithFigure() {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-folder-'));
    const folder = path.join(root, 'figures');
    fs.mkdirSync(folder);
    fs.writeFileSync(path.join(folder, 'fig.png'), Buffer.from([0x89, 0x50, 0x4e, 0x47]));
    fs.writeFileSync(path.join(folder, 'notes.txt'), 'not a figure');
    fs.writeFileSync(path.join(root, 'secret.png'), Buffer.from([1]));
    return { root, folder };
  }

  it('M6: with no folder chosen, opening is refused and the agent is told where the user chooses one', () => {
    expect(mcp.resolveInFolder('', 'fig.png')).toMatchObject({ error: expect.stringMatching(/Settings ▸ Agents/) });
  });

  it('M6: a path outside the chosen folder is refused, naming the folder', () => {
    const { folder, root } = folderWithFigure();
    for (const asked of ['../secret.png', path.join(root, 'secret.png')]) {
      const r = mcp.resolveInFolder(folder, asked);
      expect(r, asked).toMatchObject({ error: expect.stringContaining(folder) });
    }
  });

  it('M6: a link inside the folder that points outside it is refused too', () => {
    const { folder, root } = folderWithFigure();
    fs.symlinkSync(path.join(root, 'secret.png'), path.join(folder, 'link.png'));
    expect(mcp.resolveInFolder(folder, 'link.png')).toMatchObject({ error: expect.stringContaining(folder) });
  });

  it('M6: a name inside the folder resolves to it', () => {
    const { folder } = folderWithFigure();
    expect(mcp.resolveInFolder(folder, 'fig.png')).toEqual({ path: fs.realpathSync(path.join(folder, 'fig.png')) });
  });

  it('M6: list_folder lists the figures an agent may open, and only those', () => {
    const { folder } = folderWithFigure();
    const r = mcp.listFolder(folder);
    expect(r.text).toContain('fig.png');
    expect(r.text).not.toContain('notes.txt');
    expect(r.text).toContain(folder);
  });

  it('M6: open_figure outside the folder never reaches the window; inside, the window gets the figure', async () => {
    const { folder } = folderWithFigure();
    const on = new Map<string, (e: unknown, msg: unknown) => void>();
    const sent: { ch: string; msg: { callId: number; name: string; args: { dataURL?: string; name?: string } } }[] = [];
    const win = { isDestroyed: () => false, webContents: { send: (ch: string, msg: never) => sent.push({ ch, msg }), on: () => undefined } };
    const bridge = mcp.registerAgentBridge({ on: (ch: string, fn: never) => on.set(ch, fn), handle: () => undefined }, () => os.tmpdir(), () => win, '9');
    await bridge.apply({ agentsEnabled: false, agentFolder: folder });
    on.get('agent:ready')!({}, undefined);
    await expect(bridge.call('open_figure', { path: '../secret.png' })).resolves.toMatchObject({ isError: true });
    expect(sent.filter((s) => s.ch === 'agent:call')).toHaveLength(0);
    const answer = bridge.call('open_figure', { path: 'fig.png' });
    await new Promise((r) => setTimeout(r, 10));
    const call = sent.find((s) => s.ch === 'agent:call')!;
    expect(call.msg.name).toBe('open_figure');
    expect(call.msg.args.name).toBe('fig.png');
    expect(call.msg.args.dataURL).toMatch(/^data:image\/png;base64,/);
    on.get('agent:result')!({}, { callId: call.msg.callId, result: { content: [{ type: 'text', text: 'Opened' }] } });
    await expect(answer).resolves.toMatchObject({ content: [{ text: 'Opened' }] });
  });

  it('M10: saving is refused unless the user lets agents save', () => {
    const { folder } = folderWithFigure();
    expect(mcp.saveInFolder({ agentFolder: folder, agentMaySave: false }, 'out.csv', 'x')).toMatchObject({ error: expect.stringMatching(/may save/i) });
  });

  it('M10: with saving allowed, a file is written inside the folder only, and never over an existing file', () => {
    const { folder } = folderWithFigure();
    const settings = { agentFolder: folder, agentMaySave: true };
    const r = mcp.saveInFolder(settings, 'out.csv', 'x,y\n1,2');
    expect(r).toEqual({ path: path.join(fs.realpathSync(folder), 'out.csv') });
    expect(fs.readFileSync(path.join(folder, 'out.csv'), 'utf8')).toBe('x,y\n1,2');
    expect(mcp.saveInFolder(settings, 'out.csv', 'again')).toMatchObject({ error: expect.stringMatching(/already exists/) });
    expect(mcp.saveInFolder(settings, '../out.csv', 'x')).toMatchObject({ error: expect.stringContaining(folder) });
  });
});

// The code review of 2026-11-28 (docs/v2.8-mcp-cases.md, "Code review"): each finding, held by a test
describe('code review, 2026-11-28', () => {
  const mcp = require('../electron-mcp.cjs') as {
    resolveInFolder: (folder: unknown, asked: unknown) => { path: string } | { error: string };
    saveInFolder: (settings: unknown, name: unknown, content: string) => { path: string } | { error: string };
    registerAgentBridge: (
      ipcMain: unknown,
      getDir: () => string,
      getMainWindow: () => unknown,
      version: string
    ) => { apply: (s: unknown) => Promise<void>; stop: () => Promise<void>; call: (name: string, args: unknown) => Promise<unknown> };
  };
  const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-review-'));

  it('a save never follows a link out of the folder, even one whose target does not exist yet', () => {
    const root = tmp();
    const folder = path.join(root, 'figures');
    fs.mkdirSync(folder);
    const outside = path.join(root, 'outside.desktop');
    fs.symlinkSync(outside, path.join(folder, 'out.csv'));
    const r = mcp.saveInFolder({ agentFolder: folder, agentMaySave: true }, 'out.csv', 'agent text');
    expect(r).toMatchObject({ error: expect.any(String) });
    expect(fs.existsSync(outside)).toBe(false);
  });

  it('a name that only starts with two dots is inside the folder', () => {
    const folder = tmp();
    fs.writeFileSync(path.join(folder, '..notes.png'), Buffer.from([1]));
    expect(mcp.resolveInFolder(folder, '..notes.png')).toEqual({ path: path.join(fs.realpathSync(folder), '..notes.png') });
  });

  it('a character split across two chunks of a request arrives whole', async () => {
    let got: unknown = null;
    const port = await startServer(async (_name, args) => { got = args; return { content: [] }; });
    const session = await connect(port);
    const body = Buffer.from(JSON.stringify({ jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'rename_series', arguments: { name: 'Hållfasthet' } } }));
    const cut = body.indexOf(Buffer.from('å')) + 1; // between the two bytes of å
    await new Promise<void>((resolve, reject) => {
      const req = http.request({
        host: '127.0.0.1', port, path: '/mcp', method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream', authorization: `Bearer ${TOKEN}`, host: `127.0.0.1:${port}`, 'mcp-session-id': session, 'content-length': String(body.length) },
      }, (res) => { res.resume(); res.on('end', () => resolve()); });
      req.on('error', reject);
      req.write(body.subarray(0, cut));
      setTimeout(() => req.end(body.subarray(cut)), 50);
    });
    expect(got).toEqual({ name: 'Hållfasthet' });
  });

  it('turning agents on and at once off leaves nothing listening', async () => {
    const free = await new Promise<number>((resolve) => { const s = http.createServer(); s.listen(0, '127.0.0.1', () => { const p = (s.address() as { port: number }).port; s.close(() => resolve(p)); }); });
    process.env.PLOTTRACER_MCP_PORT = String(free);
    try {
      const bridge = mcp.registerAgentBridge({ on: () => undefined, handle: () => undefined }, () => tmp(), () => null, '9');
      const on = bridge.apply({ agentsEnabled: true });
      const off = bridge.apply({ agentsEnabled: false });
      await Promise.all([on, off]);
      await new Promise((r) => setTimeout(r, 50));
      const listening = await new Promise<boolean>((resolve) => {
        const req = http.request({ host: '127.0.0.1', port: free, path: '/mcp', method: 'POST' }, (res) => { res.resume(); resolve(true); });
        req.on('error', () => resolve(false));
        req.end('{}');
      });
      expect(listening).toBe(false);
      await bridge.stop();
    } finally {
      delete process.env.PLOTTRACER_MCP_PORT;
    }
  });

  it('a call is sent to the window with the time it must be done by', async () => {
    const on = new Map<string, (e: unknown, msg: unknown) => void>();
    const sent: { ch: string; msg: { callId: number; deadline?: number } }[] = [];
    const win = { isDestroyed: () => false, webContents: { send: (ch: string, msg: never) => sent.push({ ch, msg }), on: () => undefined } };
    const bridge = mcp.registerAgentBridge({ on: (ch: string, fn: never) => on.set(ch, fn), handle: () => undefined }, () => os.tmpdir(), () => win, '9');
    on.get('agent:ready')!({}, undefined);
    const before = Date.now();
    void bridge.call('get_state', {}).catch(() => undefined);
    const call = sent.find((s) => s.ch === 'agent:call')!;
    expect(call.msg.deadline).toBeGreaterThanOrEqual(before + 100000);
    on.get('agent:result')!({}, { callId: call.msg.callId, result: {} });
  });
});
