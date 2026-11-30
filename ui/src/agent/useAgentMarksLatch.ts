import { useLayoutEffect, useRef } from 'react';
import { isClick } from '../../../engine/canvasView.js';

/**
 * v2.8 P3 (docs/v2.8-mcp-cases.md): the agent's marks latch as the Alt badges do
 * (useKeyTips.ts). The person's first key press, click or switch of window takes
 * them down; a wheel zoom leaves them up.
 *
 * Unlike the Alt badges, a drag to pan leaves them up too (David, 2026-11-28),
 * so the person can pan to a mark and look at it. What is a click and what is a
 * drag is the canvas's own test (isClick), so the two never disagree; and the
 * keys that pan while held (Space, Ctrl with the left button) or only modify
 * do not count as a key press.
 */
/** A press this soon after the window came forward is the press that brought it. */
const FOCUS_CLICK_MS = 500;

const HELD_KEYS: ReadonlySet<string> = new Set(['Control', 'Shift', 'Alt', 'Meta', 'AltGraph', ' ']);

export function useAgentMarksLatch(up: boolean, takeDown: () => void): void {
  const takeDownRef = useRef(takeDown);
  takeDownRef.current = takeDown;
  // ⚑ a layout effect: listening from the moment the marks are drawn, so a key
  // pressed as soon as they show is never missed
  useLayoutEffect(() => {
    if (!up) return;
    let press: { x: number; y: number } | null = null;
    // ⚑ The person is often in another window (the agent's terminal) when the
    // marks go up; the click that brings PlotTracer forward is them coming to
    // look, not "something else" (code review, 2026-11-28)
    let focusedAt = document.hasFocus() ? -Infinity : null;
    const onFocus = () => { focusedAt = performance.now(); };
    const down = () => takeDownRef.current();
    const onKeyDown = (e: KeyboardEvent) => {
      if (!HELD_KEYS.has(e.key)) down();
    };
    const onPointerDown = (e: PointerEvent) => {
      const focusing = focusedAt === null || performance.now() - focusedAt < FOCUS_CLICK_MS;
      focusedAt = -Infinity;
      press = focusing ? null : { x: e.clientX, y: e.clientY };
    };
    const onPointerUp = (e: PointerEvent) => {
      if (press && isClick(press.x, press.y, e.clientX, e.clientY)) down();
      press = null;
    };
    const onBlur = () => { focusedAt = null; down(); };
    const onVisibility = () => {
      if (document.visibilityState === 'hidden') down();
    };
    // capture, so a control that stops the event still counts as "something else"
    window.addEventListener('keydown', onKeyDown, true);
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('pointerup', onPointerUp, true);
    window.addEventListener('blur', onBlur);
    window.addEventListener('focus', onFocus);
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      window.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('pointerup', onPointerUp, true);
      window.removeEventListener('blur', onBlur);
      window.removeEventListener('focus', onFocus);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [up]);
}
