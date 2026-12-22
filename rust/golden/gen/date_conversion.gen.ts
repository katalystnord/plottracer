import { test, vi } from 'vitest';
import { parse, getFormatString, formatDateNumber } from '../../../core/dateConversion';
import { Golden, rng } from './_golden';

/**
 * Run twice, once per zone, because a bare time lands on today's LOCAL date and the local calendar is what
 * the circular chart recorder steps by:
 *
 *   TZ=UTC              npx vitest run --config rust/golden/vitest.golden.config.ts date_conversion
 *   TZ=Europe/Stockholm npx vitest run --config rust/golden/vitest.golden.config.ts date_conversion
 *
 * writing date_conversion_utc.json and date_conversion_stockholm.json. "Now" is pinned per case with fake timers
 * and recorded in the input. Month names are the host locale's (en-US on the machine that generated these).
 */
const ZONES: Record<string, string> = { UTC: 'utc', 'Europe/Stockholm': 'stockholm' };

test('golden: model/date_conversion', () => {
  const tz = process.env.TZ ?? '';
  const suffix = ZONES[tz];
  if (!suffix) throw new Error(`set TZ to one of ${Object.keys(ZONES).join(', ')} (got "${tz}")`);
  const g = new Golden(`date_conversion_${suffix}`);
  const r = rng(303);
  const int = (n: number) => Math.floor(r() * n);
  vi.useFakeTimers({ toFake: ['Date'] });
  try {
    // Instants for "now": near midnight UTC (Stockholm is already on the next day), on the DST changes, and random.
    const nows = [
      Date.UTC(2024, 2, 5, 12), Date.UTC(2024, 2, 5, 23, 30), Date.UTC(2024, 2, 5, 22, 59, 59, 999),
      Date.UTC(2024, 5, 30, 22, 30), Date.UTC(2024, 5, 30, 21, 59), Date.UTC(2024, 11, 31, 23, 15),
      Date.UTC(2024, 2, 31, 0, 59), Date.UTC(2024, 2, 31, 1, 0), Date.UTC(2024, 9, 27, 0, 59), Date.UTC(2024, 9, 27, 1),
      Date.UTC(2000, 1, 28, 23, 30), Date.UTC(1999, 11, 31, 23, 0), 0,
    ];
    const randomNow = () => (r() < 0.5 ? nows[int(nows.length)]! : Date.UTC(1990 + int(40), int(12), 1 + int(28), int(24), int(60)));

    const fixed = [
      '', ' ', '0', '10', '0.5', '1e3', '42', '-5', 'abc', '01:02:03', '10:30', '12:30', '10/2', '1.2.3', '2019/01/01',
      '2019/03/07', '2019/03/07 04:05:00', '2019/03/07 04:05:06', '2019/03/07 04:05:06:07', '2019/03/07 04:05:06.5',
      '2019/03/07 04:05:.5', '2019/03/07 04:05:60', '2019/03/07 04:05:ab', '2019/03/07 04:60:00', '2019/03/07 04:ab:06',
      '2019/03/07 -1:00:00', '2019/03/07 23:59:59', '2019/03/07 24:00:00', '2019/03/07 ab:05:06', '2019/03/abc',
      '2019/-3/07', '2019/abc/07', '2020/02/29', '2021/01/31', '2021/02/28', '2021/02/29', '2021/02/30', '2021/02/31',
      '2021/04/31', '2021/07/02', '2024', '2024-01-01', '2024/01/01', 'abc/03/07', '1900/02/29', '2000/02/29',
      '0/1/1', '0000/01/01', '-1/12/31', '99/1/1', '275760/09/13', '275760/09/14', '-271821/04/20', '-271821/04/19',
      '1000001/1/1', '1e3/1/1', ' 2024/ 3/ 5', '+2024/+3/+5', '2024/03', '2024/3/5 7', '2024/3/5 7:8', '2024//5',
      '2024/3/5  7:8:9', '2024/3/5 7:8:9.123', '2024/3/5 7:8:9.0001', '2024/3/5 7:8:9.999999', '2024/3/5 7:8:9.5.7',
      '2024/3/5 7:8:9e-1', '2024/3/5 7:8:Infinity', '2024/3/5 7:8:9.', '12:', ':30', '12:30:45.25', '23:59:59.999',
      '1/2/3/4/5/6', '1/2/3/4/5/6/7', '2024/03/05 14:37:26.5', '\u00a02024/1/1', '2024/1/1\u00a0', '7:5 PM', '24:00',
      '-0/1/1', '2024/-0/1', '2024/1/-0', '2024/1/1 -0:00', '00012/01/01', '2024/01/01 12:30:45.678abc',
    ];
    const piece = () => {
      const k = r();
      if (k < 0.5) return String(int(r() < 0.5 ? 13 : 3000));
      if (k < 0.6) return String(int(100)) + '.' + String(int(1000));
      if (k < 0.7) return ['', 'ab', '-1', '+2', ' 3', '1e1', 'x9', '.5', '60', '24', '31', '29', '0'][int(13)]!;
      return String(int(60)).padStart(2, '0');
    };
    const randomText = () => {
      const n = 1 + int(7);
      let s = piece();
      for (let i = 1; i < n; i++) s += ['/', ':', ' ', '/', '/', ':'][int(6)]! + piece();
      return s;
    };
    const texts = [...fixed];
    for (let i = 0; i < 700; i++) texts.push(randomText());

    for (const text of texts) {
      const now = randomNow();
      vi.setSystemTime(now);
      g.add('parse', { text, now }, () => parse(text));
      g.add('getFormatString', [text], () => getFormatString(text));
    }
    // A bare time against every pinned "now": the case the zone decides.
    for (const now of nows) {
      vi.setSystemTime(now);
      for (const text of ['00:00', '12:30', '23:59:59', '01:02:03.5']) g.add('parse', { text, now }, () => parse(text));
    }

    // Formatting: the unit tests' formats, random token strings, and instants from rounding edges to invalid.
    const formats = [
      'yyyy', 'yyyy/mm', 'yyyy/mm/dd', 'yyyy/mm/dd hh', 'yyyy/mm/dd hh:ii', 'yyyy/mm/dd hh:ii:ss', 'dd hh ss yyyy ii mm',
      'dd mmm yyyy, hh:ii:ss', 'mmmm dd yyyy (mm)', 'hh:ii:ss.frac', 'hh', 'yy', 'MMMM', 'MMM', 'MM', 'SS.FRAC',
      'YYYY/MM/DD HH:II:SS', 'ss.frac', 'hh:ii', 'yyyy yyyy', 'YYYY yyyy', 'Mmm', 'plain', '', 'frac', 'ss.FRAC',
      'mmmmmm', 'yyyyy', 'dd/mm/yy', 'ii', 'ss', 'd', 'i', 's', 'h',
    ];
    const tokens = ['yyyy', 'yy', 'mmmm', 'mmm', 'mm', 'dd', 'hh', 'ii', 'ss', 'ss.frac', '.frac', 'YYYY', 'YY', 'MMMM', 'MMM', 'MM', 'DD', 'HH', 'II', 'SS', '.FRAC', '/', ':', ' ', '-', 'x', 'q'];
    for (let i = 0; i < 150; i++) {
      let f = '';
      for (let k = 1 + int(7); k > 0; k--) f += tokens[int(tokens.length)];
      formats.push(f);
    }
    const instants: number[] = [
      Date.UTC(1998, 6, 19, 8, 23, 47, 360), Date.UTC(2024, 2, 5, 14, 37, 26, 500), Date.UTC(2024, 2, 5, 23, 59, 59, 500),
      Date.UTC(2024, 2, 5, 10, 20, 29), Date.UTC(2024, 2, 5, 10, 20, 31), Date.UTC(2024, 2, 5, 10, 29), Date.UTC(2024, 2, 5, 10, 31),
      Date.UTC(2005, 0, 1), 0, -1, -0.5, 0.5, 1.5, -1.5, 8.64e15, -8.64e15, 8.64e15 + 1, NaN, Infinity, -Infinity,
      -62198755200000, -62167219200000, -62198755200001, 253402300799999, 1e15 + 0.7,
    ];
    for (let i = 0; i < 300; i++) instants.push((r() - 0.5) * 2 * 10 ** (8 + int(8)) + (r() < 0.3 ? r() : 0));
    for (let i = 0; i < 1600; i++) {
      const t = instants[int(instants.length)]!;
      const f = formats[int(formats.length)]!;
      g.add('formatDateNumber', [t, f], () => formatDateNumber(t, f));
    }

    // The local calendar the Rust is handed as a rule: local fields at an instant, and setDate across days,
    // over the DST changes (and the hours they skip or repeat).
    vi.useRealTimers();
    const edges = [
      Date.UTC(2024, 2, 24, 1, 30), Date.UTC(2024, 2, 30, 1, 30), Date.UTC(2024, 9, 20, 0, 30), Date.UTC(2024, 9, 26, 0, 30),
      Date.UTC(2024, 9, 27, 0, 30), Date.UTC(2024, 9, 27, 1, 30), Date.UTC(2024, 2, 31, 0, 59, 59, 999), Date.UTC(2024, 2, 31, 1),
      Date.UTC(1995, 8, 24, 0, 30), Date.UTC(1996, 9, 27, 0, 30), Date.UTC(1981, 2, 29, 0, 30), Date.UTC(2037, 9, 25, 0, 30),
    ];
    for (let i = 0; i < 200; i++) edges.push(Date.UTC(1982 + int(55), int(12), 1 + int(28), int(24), int(60)) + int(1000));
    for (const t of edges) {
      const d = new Date(t);
      g.add('js.localFields', [t], () => [d.getFullYear(), d.getMonth(), d.getDate(), d.getHours(), d.getMinutes(), d.getSeconds(), d.getMilliseconds()]);
      for (const days of [1, 7, -7, 31]) {
        g.add('js.setDate', [t, days], () => {
          const e = new Date(t);
          e.setDate(e.getDate() + days);
          return e.getTime();
        });
      }
    }
    for (const t of [NaN, 8.64e15, -8.64e15, 1.7, -1.7]) {
      g.add('js.setDate', [t, 7], () => {
        const e = new Date(t);
        e.setDate(e.getDate() + 7);
        return e.getTime();
      });
    }
  } finally {
    vi.useRealTimers();
  }
  g.write();
});
