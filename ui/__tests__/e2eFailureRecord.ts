/**
 * What a failed Electron test leaves behind, in `reports/e2e-failures/<test>/` (not in git).
 *
 * WHY. A test that got stuck reported "Test timed out in 15000ms" and nothing else: not the step it was on, and not
 * what was on screen. That reads as a slow machine, and on 2026-12-22 it was taken for one, while the logs showed a
 * click on the Graph type menu that left the menu open over the page. A failure has to say what it was waiting for.
 *
 * - `trace.zip`: every step and what it waited for (`npx playwright-core show-trace <file>`), the stuck one last.
 *   Without copies of the page at each step: those made the suite slower.
 * - `screen.png`: the window when the test failed.
 * - `input.json`: the pointer, focus and resize events the page received, so a click that never arrived can be told
 *   from one the app did not act on.
 */
import fs from 'node:fs';
import path from 'node:path';
import type { ElectronApplication, Page } from 'playwright-core';

export const FAILURE_ROOT = path.resolve(__dirname, '../../reports/e2e-failures');

/** A folder name from a test's name: letters and digits kept, the rest one hyphen. */
export function failureFolder(testName: string): string {
  return testName.replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '').slice(0, 120) || 'unnamed';
}

export async function startFailureRecord(app: ElectronApplication, page: Page): Promise<void> {
  await app.context().tracing.start({});
  await page.evaluate(() => {
    const seen: unknown[] = [];
    (window as unknown as { __inputSeen: unknown[] }).__inputSeen = seen;
    const name = (t: EventTarget | null) =>
      t instanceof Element ? (t.closest('[data-testid]')?.getAttribute('data-testid') ?? t.tagName) + ` <${t.tagName}.${t.getAttribute('class') ?? ''}>` : 'window';
    for (const type of ['pointerdown', 'pointerup', 'pointercancel', 'click', 'blur', 'focus', 'resize']) {
      window.addEventListener(type, (e) => {
        const m = e as MouseEvent;
        seen.push([Math.round(performance.now()), type, name(e.target), m.clientX, m.clientY]);
        if (seen.length > 200) seen.shift();
      }, true);
    }
  });
}

/** Saves the record of a failed test, drops that of a passed one. Never throws: the test's own failure is the news. */
export async function endFailureRecord(app: ElectronApplication, page: Page, testName: string, failed: boolean, root = FAILURE_ROOT): Promise<string | null> {
  if (!failed) {
    await app.context().tracing.stop().catch(() => undefined);
    return null;
  }
  const dir = path.join(root, failureFolder(testName));
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  const problems: string[] = [];
  const attempt = async (what: string, step: () => Promise<unknown>) => {
    let timer: NodeJS.Timeout | undefined;
    const late = new Promise((_, reject) => { timer = setTimeout(() => reject(new Error('no answer in 5 s')), 5000); });
    try { await Promise.race([step(), late]); } catch (e) { problems.push(`${what}: ${String(e)}`); } finally { clearTimeout(timer); }
  };
  await attempt('input.json', async () => {
    const seen = await page.evaluate(() => (window as unknown as { __inputSeen?: unknown[] }).__inputSeen ?? null);
    fs.writeFileSync(path.join(dir, 'input.json'), JSON.stringify(seen, null, 1));
  });
  await attempt('screen.png', () => page.screenshot({ path: path.join(dir, 'screen.png'), timeout: 4000 }));
  await attempt('trace.zip', () => app.context().tracing.stop({ path: path.join(dir, 'trace.zip') }));
  if (problems.length) fs.writeFileSync(path.join(dir, 'not-saved.txt'), problems.join('\n'));
  console.error(`What this failed test was doing: ${dir}`);
  return dir;
}
