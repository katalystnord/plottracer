/**
 * What Find error bars says, given what it measured on every series: a line per series for the card, and the places
 * to check.
 *
 * David, 2026-12-23: a figure without a single error bar gave 16 places to check, all saying so. What NO point has is
 * said once, on the card; only a point that differs from the others is a place to check. The rule of 2026-12-20 stands:
 * once one measurement has an error bar all are expected to, and one not found is a warning.
 */
export interface SeriesErrorFind {
  index: number;
  name: string;
  found: number;
  kept: number;
  absent: { at: { x: number; y: number }; side: 'upper' | 'lower'; why: 'no-stem' | 'runs-on' }[];
  refusal: string | null;
}

export interface ErrorBarFindReport {
  said: { text: string; warns: boolean }[];
  places: { at: [number, number]; text: string }[];
}

const NONE_AT_ALL = 'No error bars found on this figure. If it has some, drag from a data point out to its error cap.';

/**
 * The sides on which not one point of the series has an end, when the other side has some: a figure that draws only the
 * upper half, or bars that hide the lower one. With an end across as well it cannot be told from the counts, and
 * nothing is said.
 */
function nowhere(s: SeriesErrorFind): ('upper' | 'lower')[] {
  const missing = (side: string) => s.absent.filter((x) => x.side === side);
  const ends = s.found + s.kept;
  return (['upper', 'lower'] as const).filter((side) => {
    const gone = missing(side);
    const other = missing(side === 'upper' ? 'lower' : 'upper');
    // the ends found are those of the points without this side's end, less the other side's own gaps
    return ends > 0 && gone.every((x) => x.why === 'no-stem') && gone.length - other.length === ends;
  });
}

export function reportErrorBarFind(series: readonly SeriesErrorFind[], expected: boolean): ErrorBarFindReport {
  const listed = (s: SeriesErrorFind) => {
    const once = nowhere(s);
    return s.absent.filter((x) => x.why === 'runs-on' || (expected && !once.includes(x.side)));
  };
  const places = series.flatMap((s) =>
    listed(s).map((x) => ({
      at: [x.at.x, x.at.y] as [number, number],
      text:
        x.why === 'runs-on'
          ? `${s.name}: the ${x.side} error bar here runs on into other ink, so where it ends cannot be told: drag from the point to its cap.`
          : `${s.name}: the ${x.side} error bar here could not be detected, though the figure has error bars: drag from the point to its cap.`,
    }))
  );
  if (!expected && series.every((s) => !s.refusal && listed(s).length === 0)) {
    return { said: [{ text: NONE_AT_ALL, warns: false }], places };
  }
  const said = series.map((s) => {
    if (s.refusal) return { text: `${s.name}: ${s.refusal}`, warns: true };
    const ends = s.found + s.kept;
    const parts = [ends === 0 ? 'no error bar ends found' : `${s.found} error bar end${s.found === 1 ? '' : 's'} found`];
    if (s.kept) parts.push(`${s.kept} already placed and left as they were`);
    for (const side of nowhere(s)) parts.push(`no ${side} ones on any point`);
    const n = listed(s).length;
    if (n) parts.push(`${n} could not be detected, listed in Places to check`);
    // one listed is a warning, drawn with the triangle like every other one
    return { text: `${s.name}: ${parts.join('; ')}.`, warns: n > 0 };
  });
  return { said, places };
}
