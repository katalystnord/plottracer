import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { HeatmapRow } from '../../engine/heatmapRun.js';
import { HeatmapCellsTable } from '../src/panels/HeatmapCellsTable.js';

const cell = (col: number, row: number) =>
  ({
    col, row, value: col + row, source: 'color', warning: '',
    xLabel: '', yLabel: '', xIsCategory: false, yIsCategory: false,
    xMin: col, xMax: col + 1, xCentre: col + 0.5, yMin: row, yMax: row + 1, yCentre: row + 0.5,
  }) as unknown as HeatmapRow;
const cells = [0, 1].flatMap((col) => [0, 1, 2].map((row) => cell(col, row)));

/** The matrix' row and column heads, in the order they are drawn. */
function heads(orderReversed?: { x: boolean; y: boolean }) {
  const html = renderToStaticMarkup(createElement(HeatmapCellsTable, { cells, orderReversed, noCellsHint: '' }));
  const numbers = (found: RegExp) => [...html.matchAll(found)].map((m) => Number(m[1]));
  return { columns: numbers(/heatmap-col-head-(\d)/g), rows: numbers(/heatmap-row-head-(\d)/g) };
}

describe('the heatmap matrix runs the way its figure does', () => {
  it('given a first row at the TOP of the figure, it is the top row of the matrix', () => {
    expect(heads({ x: false, y: false })).toEqual({ columns: [0, 1], rows: [0, 1, 2] });
  });
  it('given a first row at the bottom, it is the bottom row', () => {
    expect(heads({ x: false, y: true })).toEqual({ columns: [0, 1], rows: [2, 1, 0] });
  });
  it('given columns that run right to left, so do the matrix columns', () => {
    expect(heads({ x: true, y: true }).columns).toEqual([1, 0]);
  });
});
