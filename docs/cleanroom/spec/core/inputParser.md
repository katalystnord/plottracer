# Spec: `core/inputParser.ts`

Interface: `docs/cleanroom/interface/core/inputParser.d.ts` in plottracer-ts.

## Purpose

Reads one calibration value as typed by a user (or loaded from a project file) and classifies it: a date
(returned as epoch milliseconds, with the format it was written in), a bracketed list (of numbers, or of
date strings), or a single number. After each call the instance's four public flags describe that call's
input. Its guiding rule is that a number must be the whole text or nothing: partial readings such as `12`
from `12abc` are refused.

## Public state

| field | after construction | meaning after a `parse` call |
|---|---|---|
| `isValid` | `false` | the call returned a non-null value |
| `isDate` | `false` | the value was a date, or a list containing date text |
| `formatting` | `null` | the date format string (from `getFormatString` in `core/dateConversion`) when `isDate`, else `null` |
| `isArray` | `false` | the value was a bracketed list |

**Every call resets all four fields first** (to `false`, `false`, `null`, `false`), so they always describe
the latest call only. A single instance is reused across many values by the axes classes
(`SpiderAxes.calibrate`, `CircularChartRecorderAxes.calibrate`, and others). Resetting `isArray` as well is
a deliberate PlotTracer fix; upstream left it stuck at `true` after the first list.

## `parse(input: unknown): number | number[] | string[] | null`

The input is classified by the first rule below that applies.

### 1. Nothing

`null` or `undefined` returns `null`; all flags stay reset.

### 2. Normalization and the caret refusal (strings only)

A string input has leading and trailing whitespace removed (standard whitespace trim). If the trimmed text
contains a `^` anywhere, the result is `null` (invalid). Non-string inputs are used as they are, untrimmed.

### 3. Single date

The (trimmed) input is handed to `parse` from `core/dateConversion` (see its spec: it needs a `/` or a `:`
and returns `null` for a number). If that yields a number, the result is that number with `isValid = true`,
`isDate = true`, `formatting = getFormatString(text of the trimmed input)`, `isArray = false`.

Because the date path runs first, any text that the date parser accepts is a date even if it could look
like arithmetic: `10/2` is the date 0010-02-01 (-61848921600000), not 5. This is intended.

### 4. Bracketed list (strings only)

Applies when the trimmed text contains at least one `[` **and** at least one `]`, at any positions and in
any order. The list body is the text with the first `[` removed and then the first `]` removed (only those
two characters; any further brackets stay in the body). The body is split at every `,`.

The list is a **date list** when the trimmed text has a `/` or a `:` at any position other than the very
first character (position 0 does not count). Otherwise it is a **number list**.

- **Date list:** the result is the array of pieces, each trimmed of surrounding whitespace, **as strings**,
  unvalidated and unconverted (a piece need not be a valid date, and empty pieces are kept). `isValid`,
  `isArray` and `isDate` are `true`, and `formatting` is `getFormatString(first piece)`.
- **Number list:** each piece is read with the whole-number rule (below). Pieces that fail are dropped
  silently; the survivors keep their order. If at least one survives, the result is that array of numbers
  with `isValid = true` and `isArray = true` (`isDate` stays `false`, `formatting` `null`). If none
  survive, this rule does not apply and classification continues to rule 5 (which then fails for any text
  containing brackets, so the overall result is `null`).

Upstream read each piece with a prefix parser (`[1 kg, 2]` became `[1, 2]`); dropping a malformed piece
instead is a deliberate PlotTracer fix.

### 5. Single number (the whole-number rule)

The input must be, in its entirety, a finite number:

- For a string: after trimming, the empty string is refused (deliberately: it must not become 0). Otherwise
  the text must convert in full under the language's standard numeric conversion of a string (the
  conversion used by `Number(text)`): decimal with optional sign, fraction and exponent (`10`, `-5`, `+5`,
  `.5`, `5.`, `1e3`), and also `0x`, `0b`, `0o` prefixed integers (`0x10` is 16, `0b101` is 5, `0o7` is 7).
  The text `Infinity`, `-Infinity` and anything that converts to a non-finite value (`1e400`) is refused;
  `NaN` is refused. Thousands separators, units, underscores, a second decimal point, ISO dashes, or any
  operator make the whole value invalid.
- For a non-string, non-null input: the same standard numeric conversion is applied to the value itself,
  and it must give a finite number. So `42` gives 42, `-3.5` gives -3.5, `1e21` gives 1e21, **`true` gives
  1, `false` gives 0, and a one-element array `[5]` gives 5**; `NaN`, `Infinity`, `{}` and `[1, 2]` are
  refused.

On success the result is the number with `isValid = true` and the other flags reset. `-0` is returned as
negative zero.

Upstream used a prefix parser here (`1,000` became 1, `5 kg` became 5, `2024-01-01` became 2024, `2+3`
became 2); the whole-number rule is a deliberate PlotTracer fix. There is no equation evaluation of any
kind.

### 6. Otherwise

`null`, with all flags reset.

## Worked examples (TZ=UTC, run on 2026-12-21)

Flags are listed as valid / date / array / formatting.

| input | result | flags |
|---|---|---|
| `"10"` | 10 | true / false / false / null |
| `"  42  "` | 42 | true / false / false / null |
| `"-5"` | -5 | true / false / false / null |
| `"1e3"` | 1000 | true / false / false / null |
| `".5"` | 0.5 | true / false / false / null |
| `"5."` | 5 | true / false / false / null |
| `"+5"` | 5 | true / false / false / null |
| `"0x10"` | 16 | true / false / false / null |
| `"-0"` | -0 | true / false / false / null |
| `"1e400"`, `"Infinity"`, `"NaN"` | null | false / false / false / null |
| `"1,000"`, `"5 kg"`, `"5%"`, `"1.2.3"`, `"1_000"` | null | false / false / false / null |
| `"2024-01-01"`, `"2+3"`, `"2*3"` | null | false / false / false / null |
| `""`, `"   "` | null | false / false / false / null |
| `"2^3"`, `"  ^  "`, `"[1^2]"` | null | false / false / false / null |
| `"2024/01/01"` | 1704067200000 | true / true / false / `"yyyy/mm/dd"` |
| `" 2024/01/01 "` | 1704067200000 | true / true / false / `"yyyy/mm/dd"` |
| `"2024/01/01 12:30"` | 1704112200000 | true / true / false / `"yyyy/mm/dd hh:ii"` |
| `"12:30"` | 1797856200000 (today 12:30 UTC) | true / true / false / `"hh:ii"` |
| `"10/2"` | -61848921600000 | true / true / false / `"yyyy/mm"` |
| `"[1, 2, 3]"` | [1, 2, 3] | true / false / true / null |
| `"[1,2]"` | [1, 2] | true / false / true / null |
| `"[1 kg, 2]"` | [2] | true / false / true / null |
| `"[1,,2]"` | [1, 2] | true / false / true / null |
| `"[1e3, -0, 0x1F]"` | [1000, -0, 31] | true / false / true / null |
| `"[1,2],[3]"` | [1, 2] | true / false / true / null |
| `"]1,2["` | [1, 2] | true / false / true / null |
| `"/[1,2]"` | [2] | true / false / true / null (the `/` at position 0 does not make it a date list; the piece `/1` fails) |
| `"[abc, def]"`, `"[]"`, `"[ ]"` | null | false / false / false / null |
| `"[1, 2"`, `"1, 2]"` | null | false / false / false / null |
| `"[2024/01/01, 2024/01/02]"` | ["2024/01/01", "2024/01/02"] | true / true / true / `"yyyy/mm/dd"` |
| `"[12:30, 13:45]"` | ["12:30", "13:45"] | true / true / true / `"hh:ii"` |
| `"[2024/01/01 12:30, 5]"` | ["2024/01/01 12:30", "5"] | true / true / true / `"yyyy/mm/dd hh:ii"` |
| `"[a/b]"` | ["a/b"] | true / true / true / `"yyyy/mm"` |
| `"[/]"` | ["/"] | true / true / true / `"yyyy/mm"` |
| `"x[1/2]"` | ["x1/2"] | true / true / true / `"yyyy/mm"` |
| `42` | 42 | true / false / false / null |
| `0` | 0 | true / false / false / null |
| `true` | 1 | true / false / false / null |
| `false` | 0 | true / false / false / null |
| `[5]` (an array value) | 5 | true / false / false / null |
| `[1, 2]` (an array value) | null | false / false / false / null |
| `{}`, `NaN`, `Infinity` | null | false / false / false / null |
| `null`, `undefined` | null | false / false / false / null |

State reset sequence (one instance): `parse("2024/01/01")` sets date true and formatting `"yyyy/mm/dd"`;
a following `parse("42")` returns 42 with date false and formatting null; `parse("[1, 2, 3]")` sets array
true; a following `parse("5")` clears it; `parse("42")` then `parse("abc")` leaves valid false.

## Tests that exercise it

- `core/__tests__/inputParserGuards.test.ts`
- `core/__tests__/inputParserState.test.ts`
- `core/__tests__/foundation.test.ts`
- Indirectly through every axes calibration: `core/__tests__/mapAxes.test.ts`,
  `core/__tests__/polarAxes.test.ts`, `core/__tests__/circularChartRecorderAxes.test.ts`,
  `core/__tests__/barCalibrateGuards.test.ts`, `core/__tests__/plotDataAxesRoundTrip.test.ts`,
  `engine/__tests__/contourType.test.ts`, `engine/__tests__/digImport.test.ts`,
  `engine/__tests__/barDerivedValue.test.ts`.

## Behavior that looks like a defect (preserved by this spec, flagged)

1. A date list is accepted without validating its pieces: `[a/b]` and `[2024/01/01 12:30, 5]` are valid
   date lists.
2. Extra brackets are silently absorbed: `[1,2],[3]` returns `[1, 2]`, losing the 3 without any signal;
   `]1,2[` is accepted.
3. Non-string inputs go through the language's general numeric conversion, so `true`, `false` and `[5]`
   are valid numbers. No current caller passes those, as far as the callers read show.
