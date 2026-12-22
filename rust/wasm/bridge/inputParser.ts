/**
 * core/inputParser.ts with its work done by plottracer-core (model::input_parser). Same class and API; the
 * rustSwap plugin puts this file in the module's place. The state lives in the Rust parser and is mirrored onto
 * the public fields after every parse.
 */
import { hostZone } from './marshal';
import * as w from './wasm';

export class InputParser {
  isValid = false;
  isDate = false;
  formatting: string | null = null;
  isArray = false;
  private readonly inner = new w.InputParser();

  parse(input: unknown): number | number[] | string[] | null {
    let r: w.ParsedValue;
    if (input === null || input === undefined) r = this.inner.parseValue(true, undefined, NaN, Date.now(), hostZone);
    else if (typeof input === 'string') r = this.inner.parseValue(false, input, NaN, Date.now(), hostZone);
    else {
      // anything else is read as the number it converts to (a symbol, which cannot convert, as nothing)
      let n: number | null;
      try {
        n = typeof input === 'number' ? input : Number(input);
      } catch {
        n = null;
      }
      r = this.inner.parseValue(n === null, undefined, n ?? NaN, Date.now(), hostZone);
    }
    this.isValid = this.inner.isValid;
    this.isDate = this.inner.isDate;
    this.formatting = this.inner.formatting ?? null;
    this.isArray = this.inner.isArray;
    const kind = r.kind;
    const out = kind === 0 ? null : kind === 1 ? r.numbers[0]! : kind === 2 ? Array.from(r.numbers) : r.strings;
    r.free();
    return out;
  }
}
