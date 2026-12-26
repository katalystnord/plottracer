# Spec: `core/dateConversion.ts`

Interface: `docs/cleanroom/interface/core/dateConversion.d.ts` in plottracer-ts.

## Purpose

Turns the date and time text a user types as an axis calibration value (for example `2024/01/01` or
`12:30`) into a number, the count of milliseconds since 1970-01-01T00:00:00 UTC, and turns such numbers back
into text in a small token format (`yyyy/mm/dd hh:ii:ss` and relatives). It also infers, from a typed date
string, the format string that would print it back in the same shape. All calendar arithmetic is UTC and
proleptic Gregorian.

All examples below were obtained by running the current code with `TZ=UTC` and an `en-US` locale unless a
different zone or locale is named.

---

## `parse(input: unknown): number | null`

### Result

Milliseconds since the Unix epoch (UTC) for a valid date/time, or `null` for anything else. Never throws.

### Gate

- `null` or `undefined` returns `null`.
- Otherwise the input is converted to text with the language's default string conversion (so a number `10`
  becomes `"10"`). If that text contains neither a `/` nor a `:` the result is `null`, whatever the input's
  type. **This is a deliberate PlotTracer fix**: a plain number (or numeric text) is never a date, so
  `parse(0)`, `parse(1)`, `parse(10)`, `parse("0")`, `parse("12")`, `parse(2024.5)` all return `null`. (The
  upstream behavior applied the gate only to strings and read a bare number 0..23 as an hour of today.)
- No trimming happens here. Leading or trailing whitespace counts as a separator (see below), usually
  producing an empty field and therefore `null`. (`InputParser` trims before calling.)

### Grammar

The text is split into fields at every single `/`, space, or `:` character. Each separator character
separates exactly two fields, so two adjacent separators produce an empty field between them, and a leading
or trailing separator produces an empty first or last field.

- If there are more than 6 fields the result is `null`.
- **Date form** (the text contains at least one `/`): fields are, in order, year, month, day, hour, minute,
  second. Year and month are always present (a `/` guarantees at least two fields). Missing trailing fields
  default to: day 1, hour 0, minute 0, second 0.
- **Time form** (no `/`, so at least one `:`): fields are hour, minute, second; any fields after the third
  are ignored (not validated). Missing minute or second defaults to 0. The calendar date is **today's date
  in the machine's local time zone** (local year, month and day of the moment `parse` runs), which is then
  combined with the typed time as a UTC instant. So the result changes from day to day.

### Reading each field

- Year, month, day, hour and minute are each read as the longest leading integer of the field, in base 10:
  optional leading whitespace, an optional `+` or `-` sign, then digits; anything after the digits is
  ignored. So `2024x` reads as 2024, `01T12` as 1, `12.7` as 12, `1.9` as 1, `+2024` as 2024, `-5` as -5. A
  field with no leading digits (including an empty field) is invalid and the whole result is `null`.
- The second is read as the longest leading decimal number of the field (sign, digits, optional fraction,
  optional exponent: `15.5abc` reads 15.5, `1e1` reads 10, `.5` reads 0.5, `15e-1` reads 1.5). If no number
  can be read the result is `null`. The whole seconds are that value truncated toward zero.
- Milliseconds come from the second field only, and only when both of these hold:
  1. the field's text contains a `.`, and
  2. (the decimal value of the field) minus (its whole seconds), computed in IEEE double precision, is at
     least 0.001.

  When they hold, the milliseconds are: take the characters after the first `.` up to (not including) any
  second `.`, read them as a decimal fraction (that is, `.` followed by those characters, longest leading
  decimal number), multiply by 1000 in double precision, and truncate toward zero. Otherwise milliseconds
  are 0. Consequences, all verified: `15.5` gives 500 ms, `15.25` gives 250, `15.291` gives 291, `15.007`
  gives 7, `15.0011` gives 1, `15.9999` gives 999, `15.0005` gives 0, `15.` gives 0, `15.1.2` gives 100,
  `15e-1` gives 0 ms (no `.` in the text; the seconds are 1). Because of condition 2, a fraction of exactly
  `.001` is kept for whole seconds 0, 4 to 7 and 16 to 31, and dropped (0 ms) for 1 to 3, 8 to 15 and 32
  to 59. Every other three-digit fraction `.002` to `.999` is kept exactly for every second 0 to 59, and
  every two-digit fraction `.01` to `.99` gives exactly ten times its value.
- A negative second whose truncation is zero (for example `-0.5`) is accepted as second 0 with 0 ms.

### Validation (any failure returns `null`)

- month 1..12, day 1..31, hour 0..23, minute 0..59, second 0..59 (after truncation).
- **Real calendar date (deliberate PlotTracer fix):** the year/month/day must exist in the proleptic
  Gregorian calendar. `2021/02/31` and `2023/02/29` return `null`; `2024/02/29` is accepted. Nothing rolls
  over into the next month.
- The year is taken literally, with no two-digit-year mapping: `24/01/01` is the year 24 AD, `0/1/1` is
  year 0 (1 BC), `-5/01/01` is year -5.
- The instant must be representable as a JavaScript date (within plus or minus 8.64e15 ms of the epoch);
  years beyond that (for example `300000/1/1`) return `null`. The two boundary years themselves (275760
  and -271821) are not specified: the current code returns `null` for `275760/09/13` and `275760/09/14`,
  but whether it accepts an earlier date in year 275760 depends on the month in which it runs. Returning
  `null` for any date in a boundary year is acceptable.
- **Independent of the run date (deliberate PlotTracer fix):** the result for a date-form string must not
  depend on what day of the month it is when `parse` runs (a February date parsed on the 31st of some month
  must still give the February date).

### Formula

For a valid input, result = milliseconds from 1970-01-01T00:00:00.000 UTC to
year-month-day hour:minute:second.milliseconds UTC, proleptic Gregorian, astronomical year numbering.

### Worked examples (TZ=UTC; "today" was 2026-12-21)

| input | result | as ISO |
|---|---|---|
| `"2024/01/01"` | 1704067200000 | 2024-01-01T00:00:00.000Z |
| `"2024/1/5"` | 1704412800000 | 2024-01-05T00:00:00.000Z |
| `"2024/03"` | 1709251200000 | 2024-03-01T00:00:00.000Z |
| `"2024/1"` | 1704067200000 | 2024-01-01T00:00:00.000Z |
| `"1/1"` | -62135596800000 | 0001-01-01T00:00:00.000Z |
| `"10/2"` | -61848921600000 | 0010-02-01T00:00:00.000Z |
| `"24/01/01"` | -61409836800000 | 0024-01-01T00:00:00.000Z |
| `"0/1/1"` | -62167219200000 | 0000-01-01T00:00:00.000Z |
| `"-5/01/01"` | -62324985600000 | -000005-01-01T00:00:00.000Z |
| `"2024/01/01 12"` | 1704110400000 | 2024-01-01T12:00:00.000Z |
| `"2024/01/01 12:30"` | 1704112200000 | 2024-01-01T12:30:00.000Z |
| `"2024/01/01 12:30:15"` | 1704112215000 | 2024-01-01T12:30:15.000Z |
| `"2024/01/01 12:30:15.5"` | 1704112215500 | 2024-01-01T12:30:15.500Z |
| `"2024/01/01 12:30:15.001"` | 1704112215000 | 2024-01-01T12:30:15.000Z (the dropped millisecond) |
| `"2024/01/01 12:30:-0.5"` | 1704112200000 | 2024-01-01T12:30:00.000Z |
| `"2024/01/01 12:30:1e1"` | 1704112210000 | 2024-01-01T12:30:10.000Z |
| `"2024/01/01 12:30:.5"` | 1704112200500 | 2024-01-01T12:30:00.500Z |
| `"2024/1/1/1"` | 1704070800000 | 2024-01-01T01:00:00.000Z (fourth field is the hour) |
| `"2024x/01/01"` | 1704067200000 | 2024-01-01T00:00:00.000Z |
| `"2024/01/01T12"` | 1704067200000 | 2024-01-01T00:00:00.000Z (day field reads 1) |
| `"2024/02/29"` | 1709164800000 | 2024-02-29T00:00:00.000Z |
| `"12:30"` | 1797856200000 | 2026-12-21T12:30:00.000Z |
| `"12:30:15.5"` | 1797856215500 | 2026-12-21T12:30:15.500Z |
| `"1:2:3:4"` | 1797814923000 | 2026-12-21T01:02:03.000Z (fourth field ignored) |
| `"12:30:15:x"` | 1797856215000 | 2026-12-21T12:30:15.000Z (fourth field ignored) |
| `"1 2:3"` | 1797814923000 | 2026-12-21T01:02:03.000Z (space is a separator) |

Inputs that return `null`: `"2024"`, `"2024/"`, `"2024//01"`, `" 2024/01/01"`, `"2024/01/01 "`,
`"2024/01/01  12:00"`, `"2024/01/01 1:2:3:4"` (7 fields), `"1/2/3/4/5/6/7"`, `"2023/02/29"`, `"2021/02/31"`,
`"2024/13/01"`, `"2024/00/01"`, `"2024/01/32"`, `"2024/01/01 24"`, `"2024/01/01 23:60"`,
`"2024/01/01 23:59:60"`, `"300000/1/1"`, `":30"`, `"12:"`, `"12:30 "`, `"24:00"`, `"a:b"`,
`"hello"`, `0`, `1`, `10`, `"0"`, `"12"`, `2024.5`, `null`, `undefined`.

---

## `getFormatString(dateString: string): string`

Returns the format string that describes the shape of `dateString`. It does not validate the string. Split
`dateString` into fields exactly as `parse` does (single `/`, space or `:` separators, empty fields counted)
and let N be the number of fields (always at least 1, since even the empty string is one empty field). Let
D be whether `dateString` contains a `/`.

The result is built from these pieces, each included when its condition holds, concatenated in this order:

| condition | piece when D | piece when not D |
|---|---|---|
| N >= 1 (always) | `yyyy` | `hh` |
| N >= 2 | `/mm` | `:ii` |
| N >= 3 | `/dd` | `:ss` |
| N >= 4 | ` hh` | ` hh` |
| N >= 5 | `:ii` | `:ii` |
| N = 6 exactly | `:ss` | `:ss` |

So N greater than 6 yields the same as N = 5. Only the field count and the presence of `/` matter, never
which separator sits where.

Worked examples:

| input | result |
|---|---|
| `"2024/01/01"` | `yyyy/mm/dd` |
| `"2024/01"` | `yyyy/mm` |
| `"2024/01/01 12"` | `yyyy/mm/dd hh` |
| `"2024/01/01 12:30"` | `yyyy/mm/dd hh:ii` |
| `"2024/01/01 12:30:15"` | `yyyy/mm/dd hh:ii:ss` |
| `"2024/01/01 12:30:15.5"` | `yyyy/mm/dd hh:ii:ss` |
| `"1/2/3/4/5/6/7"` | `yyyy/mm/dd hh:ii` |
| `"12:30"` | `hh:ii` |
| `"12:30:15"` | `hh:ii:ss` |
| `"1 2 3"` | `hh:ii:ss` |
| `"1:2:3:4"` | `hh:ii:ss hh` |
| `"2024"` | `hh` |
| `"12"` | `hh` |
| `""` | `hh` |
| `"/"` | `yyyy/mm` |

---

## `formatDateNumber(dateNumber: number, formatString: string): string`

Renders the instant `dateNumber` (milliseconds since the epoch, UTC) as text according to `formatString`.
All fields are read in UTC.

### Step A: rounding granularity (observable, and ordered)

The instant is first converted to an integer number of milliseconds the way a JavaScript `Date` does
(truncation toward zero of a fractional value: 1.7 becomes 1, -1.7 becomes -1; NaN stays NaN). It is then
rounded to a multiple of a granularity G chosen by scanning the **raw** `formatString` (before any case
normalization) for lowercase letters, taking the first rule that matches:

| the raw format contains | G |
|---|---|
| the substring `frac` | 1 ms (no rounding) |
| else the letter `s` anywhere | 1000 ms |
| else the letter `i` anywhere | 60000 ms |
| else the letter `h` anywhere | 3600000 ms |
| else the letter `d` anywhere | 86400000 ms |
| otherwise (including `m` or `y` only, or nothing) | 1 ms |

The letters are matched anywhere, including inside literal words (a format `days dd` contains `s` and so
rounds to the second). Uppercase letters do not count, so an all-uppercase format such as
`YYYY/MM/DD HH:II:SS` is never rounded and its seconds are truncated rather than rounded. Rounding is to
the nearest multiple of G with an exact half going toward positive infinity: rounded = G x round_half_up(t
/ G). So -500 ms at G = 1000 becomes 0 (shown as `-0`, which prints as 0), and -1500 becomes -1000.

Rounding to the day means any time at or after 12:00 UTC prints as the **next** day under a format like
`yyyy/mm/dd` (see examples). Rounding happens before any field is extracted, so it can carry into the
minute, hour, day, month and year.

### Step B: token substitution

Every replacement below affects only the **first** occurrence of its token, searching the whole current
text (which already contains earlier replacements). Text that is not a token is copied unchanged.

1. Case normalization, in this order, each first occurrence only: `YYYY` to `yyyy`, `YY` to `yy`, `MMMM`
   to `mmmm`, `MMM` to `mmm`, `MM` to `mm`, `DD` to `dd`, `HH` to `hh`, `II` to `ii`, `SS` to `ss`, `.FRAC`
   to `.frac`.
2. Substitution, in this order, each first occurrence only:
   - `yyyy`: the full UTC year as plain decimal text, no padding (2024 gives `2024`, year 5 gives `5`,
     year -5 gives `-5`).
   - `yy`: the remainder of the year divided by 100 with the sign of the year (truncated remainder), as
     text, prefixed with `0` when that remainder is below 10. 2024 gives `24`, 2005 gives `05`, 2000 gives
     `00`, year -5 gives `0-5`, year -3 gives `0-3`.
   - `mmmm`: the long month name, `mmm`: the short month name (see "Month names" below).
   - `mm`: month number 1..12, two digits with a leading zero.
   - `dd`: day of month, two digits.
   - `hh`: hour 0..23, two digits.
   - `ii`: minute, two digits.
   - `ss.frac`: two-digit seconds, a `.`, then milliseconds as three digits with leading zeros.
   - `ss`: two-digit seconds.

   "Two digits" means: the number's decimal text prefixed with `0`, then only the last two characters kept.
   "Three digits" means prefixed with `00`, last three kept. For a NaN instant each such field becomes `aN`
   (the last two characters of `0NaN`) and the year becomes `NaN`.

Observable consequences of first-occurrence-only and of the order: `yyyy yyyy` gives `2024 24yy`
(the second `yyyy` contains a `yy` that the two-digit-year rule consumes), `mm/mm` gives `03/mm`, and a
`.frac` not directly after `ss` is left as literal text.

### Month names

Long and short month names come from the host's default locale (the runtime's `toLocaleString` with no
locale argument, options `{ month: 'long' }` and `{ month: 'short' }`). In `en-US` they are `January` ...
`December` and `Jan` ... `Dec` (`May` for both); in `sv-SE` they are `januari` ... `december` and `jan.`,
`feb.`, `mars`, `apr.`, `maj`, `juni`, `juli`, `aug.`, `sep.`, `okt.`, `nov.`, `dec.`.

**Current defect, reproduced (see "Defects" below):** the table of names is built in a way that depends on
the machine's time zone. In zones east of UTC (verified Europe/Stockholm and Asia/Tokyo) the current code
names month 1 `February` and month 2 `March` (`February/Feb,March/Mar,March/Mar,April/Apr,...`); in UTC and
America/New_York the names are correct. A rewrite should produce the correct name for every month in every
zone; this is a spec-level deliberate difference to flag in the black-box comparison (run it with
`TZ=UTC`).

Nothing in the app produces `mmmm` or `mmm` today (`getFormatString` emits numeric tokens only); they can
arrive only from a hand-edited or foreign project file.

### Worked examples (TZ=UTC, en-US)

With T = 2024-03-05T14:37:26.500Z (1709649446500):

| format | result |
|---|---|
| `yyyy/mm/dd hh:ii:ss` | `2024/03/05 14:37:27` (rounded to the second) |
| `yyyy/mm/dd` | `2024/03/06` (rounded to the day: past noon) |
| `yyyy/mm` | `2024/03` |
| `yyyy` | `2024` |
| `hh:ii` | `14:37` |
| `hh:ii:ss` | `14:37:27` |
| `hh` | `15` (rounded to the hour) |
| `dd` | `06` |
| `ii` | `37` |
| `yy` | `24` |
| `ss.frac` | `26.500` |
| `hh:ii:ss.frac` | `14:37:26.500` |
| `mmmm` | `March` |
| `mmm` | `Mar` |
| `MMMM yyyy` | `March 2024` |
| `dd mmm yy` | `06 Mar 24` |
| `YYYY-MM-DD` | `2024-03-05` (uppercase: no rounding) |
| `YYYY/MM/DD HH:II:SS` | `2024/03/05 14:37:26` (uppercase: truncated) |
| `SS.FRAC` | `26.500` |
| `yyyy yyyy` | `2024 24yy` |
| `mm/mm` | `03/mm` |
| `days dd` | `days 05` |
| `x` | `x` |
| (empty) | (empty) |

With M = 2024-03-05T23:59:59.500Z: `yyyy/mm/dd hh:ii:ss` gives `2024/03/06 00:00:00`; `yyyy/mm/dd hh:ii`
gives `2024/03/06 00:00`; `yyyy/mm/dd hh` gives `2024/03/06 00`; `yyyy/mm/dd` gives `2024/03/06`; `yyyy/mm`
gives `2024/03`; `ss.frac` gives `59.500`; `hh:ii` gives `00:00`.

Other cases:

| dateNumber | format | result |
|---|---|---|
| 2024-03-05T12:00:00.000Z | `yyyy/mm/dd` | `2024/03/06` (exact noon rounds up) |
| one ms before that | `yyyy/mm/dd` | `2024/03/05` |
| Date.UTC(2024,2,5,10,20,29) | `hh:ii` | `10:20` |
| Date.UTC(2024,2,5,10,20,31) | `hh:ii` | `10:21` |
| Date.UTC(2024,2,5,10,29) | `hh` | `10` |
| Date.UTC(2024,2,5,10,31) | `hh` | `11` |
| Date.UTC(2005,0,1) | `yy` | `05` |
| Date.UTC(2000,0,1) | `yy` | `00` |
| 1.7 | `ss.frac` | `00.001` |
| -1.7 | `ss.frac` | `59.999` |
| -500 | `hh:ii:ss` | `00:00:00` |
| -1500 | `hh:ii:ss` | `23:59:59` |
| NaN | `yyyy/mm/dd` | `NaN/aN/aN` |
| an instant in year -5 | `yyyy yy` | `-5 0-5` |

### Callers (for context)

- `core/exportValues.ts` formats date columns (it never passes a NaN or out-of-range instant; it emits
  `null` instead).
- `ui/src/panels/SpreadsheetTable.tsx` formats date cells for display.
- `core/inputParser.ts` uses `parse` and `getFormatString`.
- Format strings reach `formatDateNumber` from `getFormatString` (via `InputParser.formatting`, stored as
  an axis's initial date format and in project files) or from project files directly.

## Tests that exercise it

- `core/__tests__/dateConversion.test.ts`
- `core/__tests__/dateConversionParsing.test.ts`
- `core/__tests__/dateFormatting.test.ts`
- `core/__tests__/dateFormattingTokens.test.ts`
- `core/__tests__/inputParserGuards.test.ts` (number inputs are not dates)
- `core/__tests__/exportValues.test.ts`, `engine/__tests__/projectFile.test.ts` (indirectly)

## Defects observed (described, not fixed)

1. **Month names shift in time zones east of UTC.** With `TZ=Europe/Stockholm` or `TZ=Asia/Tokyo`,
   `mmmm` for January prints `February` and for February prints `March`. Only affects `mmmm`/`mmm`, which
   nothing in the app generates.
2. **A one-millisecond fraction is lost for some seconds.** `.001` is dropped for whole seconds 1 to 3,
   8 to 15 and 32 to 59 because of a floating-point comparison (see "Reading each field"). The spec above
   preserves it for parity; a rewrite may choose to keep `.001` always and record that as a deliberate
   difference.
3. **Time-only values depend on the run date and the local zone's calendar date**, so a calibration typed
   as `12:30` today gives a different number tomorrow. Inherited behavior, preserved.
