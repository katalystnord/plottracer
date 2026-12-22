// The no-panic check for the exported classes, which the harness does not reach: it replays plain function calls, and
// an object cannot move to another instance. Every method is called with every damaged argument, from an empty object
// and from one in ordinary use, and everything readable is read afterwards. Refusing and throwing are fine; a trap
// is a failure, and in the app it is a blank window.
import { describe, expect, it } from 'vitest';
import * as w from '../bridge/wasm';

const NUMBERS = [NaN, Infinity, -Infinity, 0, -1, 0.5, 1e308, -1e308, 2 ** 31, 2 ** 32, -(2 ** 31), 1e-300];
const STRINGS = ['', 'x', '\u0000', 'NaN', '2024/13/45', '[', '1,,2', '1e999'];
const LISTS = [[], [NaN], [Infinity, -Infinity], [0.5, 0.25], [-1], [1e308, 1, 2]].map((l) => Float64Array.from(l));

type Obj = Record<string, unknown>;
type Method = [name: string, good: unknown[]];

function trapped(what: string, f: () => unknown): void {
  try {
    f();
  } catch (e) {
    if (e instanceof WebAssembly.RuntimeError) throw new Error(`${what} trapped: ${String(e)}`, { cause: e });
  }
}

function damaged(a: unknown): unknown[] {
  if (typeof a === 'number') return NUMBERS;
  if (typeof a === 'string') return STRINGS;
  if (ArrayBuffer.isView(a)) return LISTS;
  if (typeof a === 'boolean') return [!a];
  return [{ offset: () => NaN }, { offset: () => 1e308 }];
}

/** Reads every getter and calls every method that takes nothing. */
function readAll(o: Obj, what: string): void {
  const proto = Object.getPrototypeOf(o) as object;
  for (const [name, d] of Object.entries(Object.getOwnPropertyDescriptors(proto))) {
    if (name === 'constructor' || name === 'free' || name.startsWith('__')) continue;
    if (d.get) trapped(`${what}, then ${name}`, () => o[name]);
    else if (typeof d.value === 'function' && d.value.length === 0) trapped(`${what}, then ${name}()`, () => (o[name] as () => unknown)());
  }
}

const axis: Method[] = [
  ['bandCoordinateAt', [5, 5]],
  ['bandIndexAt', [5, 5]],
  ['moveTick', [1, 5, 5]],
  ['restoreTickParams', [Float64Array.of(0.2, 0.6), true]],
  ['setConvention', ['edge']],
];

const CLASSES: { name: string; states: Record<string, () => unknown>; methods: Method[] }[] = [
  {
    name: 'BandedAxis',
    states: {
      empty: () => new w.BandedAxis(),
      'in use': () => {
        const a = new w.BandedAxis();
        a.setEdges(0, 0, 100, 0);
        a.setCount(4);
        return a;
      },
    },
    methods: [...axis, ['setCount', [4]], ['setEdges', [0, 0, 9, 9]], ['moveEdges', [0, 0, 9, 9]]],
  },
  {
    name: 'CategoryAxis',
    states: {
      empty: () => new w.CategoryAxis(),
      'in use': () => {
        const a = new w.CategoryAxis();
        a.setAxisEdges(0, 0, 100, 0);
        a.setCategoryCount(4);
        return a;
      },
    },
    methods: [
      ...axis,
      ['addCategory', ['a']],
      ['getCategoryIndex', ['a']],
      ['removeCategory', [1]],
      ['renameCategory', [1, 'b']],
      ['reorderCategories', [Float64Array.of(3, 2, 1, 0)]],
      ['setAxisEdges', [0, 0, 9, 9]],
      ['setCategoryCount', [4]],
      ['setClicked', ['edges']],
    ],
  },
  {
    name: 'ConnectedPoints',
    states: {
      empty: () => new w.ConnectedPoints(2),
      'in use': () => {
        const c = new w.ConnectedPoints(2);
        c.addConnection(Float64Array.of(0, 0, 3, 4));
        return c;
      },
    },
    methods: [
      ['addConnection', [Float64Array.of(1, 2, 3, 4)]],
      ['getConnectionAt', [0]],
      ['getDistance', [0]],
    ],
  },
  {
    name: 'InputParser',
    states: { empty: () => new w.InputParser() },
    methods: [['parseValue', [false, '2024/01/02', 1, 0, { offset: () => 0 }]]],
  },
];

describe('a damaged call to an exported class never traps', () => {
  for (const c of CLASSES) {
    for (const [state, make] of Object.entries(c.states)) {
      it(`${c.name}, ${state}`, () => {
        for (const [method, good] of c.methods) {
          expect(typeof (make() as Obj)[method], method).toBe('function');
          for (let k = 0; k < good.length; k++) {
            for (const bad of damaged(good[k])) {
              const o = make() as Obj;
              const args = good.map((g, i) => (i === k ? bad : g));
              const what = `${c.name}.${method} with argument ${k} = ${typeof bad === 'object' ? JSON.stringify(bad) : String(bad)}`;
              trapped(what, () => (o[method] as (...a: unknown[]) => unknown)(...args));
              readAll(o, what);
              (o as { free(): void }).free();
            }
          }
        }
      });
    }
  }

  it('covers every exported class that has a public constructor', () => {
    const constructible = Object.entries(w).filter(([, v]) => typeof v === 'function' && /^class/.test(String(v)) && /constructor\(/.test(String(v))).map(([n]) => n);
    expect(constructible.sort()).toEqual(CLASSES.map((c) => c.name).sort());
  });
});
