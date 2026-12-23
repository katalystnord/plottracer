import { test } from 'vitest';
import { XMLParser } from 'fast-xml-parser';
import { isEngaugeDocument, readEngaugeProject, countEngaugeFigures, importEngaugeFigure } from '../../../engine/digImport';
import type { Dataset } from '../../../core/dataset';
import { Golden, rng } from './_golden';

const PROBES: [number, number][] = [[0, 0], [100, 50], [37.5, -12.25], [640, 480]];

/** What an imported figure holds, in plain data: the axes read back through pixelToData, the calibration as entered,
 *  the datasets' pixels and readings, the image and the notes. */
/** engine_starry_import.gen.ts's summary, copied so importing that file does not also run its test. */
function summarize(fig: { configId: string; axes: unknown; datasets: Dataset[]; imageDataURL: string | null; notes: string[] }) {
  const axes = fig.axes as {
    pixelToData(x: number, y: number): number[];
    calibration: { getCount(): number; getPoint(i: number): { px: number; py: number; dx: unknown; dy: unknown } } | null;
    isLogX?(): boolean; isLogY?(): boolean; noRotation?(): boolean;
    isThetaDegrees?(): boolean; isThetaClockwise?(): boolean; isRadialLog?(): boolean;
  };
  const cal = axes.calibration;
  const points = cal ? Array.from({ length: cal.getCount() }, (_, i) => cal.getPoint(i)) : [];
  return {
    configId: fig.configId,
    flags: fig.configId === 'xy'
      ? { isLogX: axes.isLogX!(), isLogY: axes.isLogY!(), noRotation: axes.noRotation!() }
      : { isThetaDegrees: axes.isThetaDegrees!(), isThetaClockwise: axes.isThetaClockwise!(), isRadialLog: axes.isRadialLog!() },
    calibration: points.map((p) => ({ px: p.px, py: p.py, dx: p.dx, dy: p.dy })),
    probes: PROBES.map(([x, y]) => axes.pixelToData(x, y)),
    datasets: fig.datasets.map((d) => ({
      name: d.name,
      pixels: d.getAllPixels().map((p) => [p.x, p.y]),
      data: d.getAllPixels().map((p) => axes.pixelToData(p.x, p.y)),
    })),
    imageDataURL: fig.imageDataURL,
    notes: fig.notes,
  };
}

const enc = (s: string) => new TextEncoder().encode(s);
const b64 = (b: Uint8Array) => Buffer.from(b).toString('base64');
const binB64 = (bytes: number[]) => Buffer.from(Uint8Array.from(bytes)).toString('base64');

/** digImport's own parser options, for recording the XML layer on its own. */
const parseXml = (xml: string) =>
  new XMLParser({
    ignoreAttributes: false,
    attributeNamePrefix: '@',
    parseAttributeValue: false,
    parseTagValue: false,
    cdataPropName: '#cdata',
    trimValues: true,
  }).parse(xml);

const PNG = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01];
const FRAME = [0x00, 0x00, 0x00, 0x01];

interface Pt { sx: number; sy: number; gx: number; gy: number; xOnly?: boolean }
interface DigOpts {
  type?: string;
  scaleX?: string;
  scaleY?: string;
  axisPoints?: Pt[];
  curves?: { name: string; pts: [number, number][] }[];
  payload?: string | null;
  version?: string | null;
  flat?: boolean;
  errorReport?: boolean;
  thetaUnits?: string | null;
  systems?: number;
}

const L: Pt[] = [
  { sx: 100, sy: 500, gx: 0, gy: 0 },
  { sx: 600, sy: 500, gx: 10, gy: 0 },
  { sx: 100, sy: 100, gx: 0, gy: 1 },
];

/** The digImport tests' `.dig` builder, extended so every attribute can be left out. */
function makeDig(o: DigOpts = {}): string {
  const {
    type = 'Cartesian',
    scaleX = 'Linear',
    scaleY = 'Linear',
    axisPoints = L,
    curves = [{ name: 'Curve1', pts: [[100, 100], [600, 500], [350, 300]] }],
    payload = binB64([...FRAME, ...PNG]),
    version = '11.0',
    flat = false,
    errorReport = false,
    thetaUnits = 'Degrees (DDD.DDDDD)',
    systems = 1,
  } = o;
  const axisXml = axisPoints
    .map(
      (p) =>
        `<Point IsAxisPoint="True" IsXOnly="${p.xOnly ? 'True' : 'False'}">` +
        `<PositionScreen X="${p.sx}" Y="${p.sy}"/><PositionGraph X="${p.gx}" Y="${p.gy}"/></Point>`
    )
    .join('');
  const curvesXml = curves
    .map(
      (c) =>
        `<Curve CurveName="${c.name}"><CurvePoints>` +
        c.pts.map(([x, y]) => `<Point><PositionScreen X="${x}" Y="${y}"/></Point>`).join('') +
        `</CurvePoints></Curve>`
    )
    .join('');
  const image = payload === null ? '' : `<Image Width="640" Height="480"><![CDATA[${payload}]]></Image>`;
  const units = thetaUnits === null ? '' : ` UnitsThetaString="${thetaUnits}"`;
  const coords = `<Coords Type="0" TypeString="${type}" ScaleXThetaString="${scaleX}" ScaleYRadiusString="${scaleY}"${units}/>`;
  const body = coords + `<Curve CurveName="Axes"><CurvePoints>${axisXml}</CurvePoints></Curve><CurvesGraphs>${curvesXml}</CurvesGraphs>`;
  const inner = flat ? body : Array.from({ length: systems }, () => `<CoordSystem>${body}</CoordSystem>`).join('');
  const ver = version === null ? '' : ` VersionNumber="${version}"`;
  const doc = `<Document${ver}>${image}${inner}</Document>`;
  const root = errorReport ? `<ErrorReport><Application VersionNumber="11.0"/>${doc}</ErrorReport>` : doc;
  return `<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE engauge>\n${root}`;
}

/** A document around hand-written XML for the Document's inside. */
const wrap = (inside: string, head = `<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE engauge>\n`) =>
  `${head}<Document VersionNumber="11.0">${inside}</Document>`;
const GOOD_COORDS = `<Coords TypeString="Cartesian" ScaleXThetaString="Linear" ScaleYRadiusString="Linear"/>`;
const axisPt = (sx: number, sy: number, gx: number, gy: number) =>
  `<Point><PositionScreen X="${sx}" Y="${sy}"/><PositionGraph X="${gx}" Y="${gy}"/></Point>`;
const GOOD_AXES = `<Curve CurveName="Axes"><CurvePoints>${axisPt(100, 500, 0, 0)}${axisPt(600, 500, 10, 0)}${axisPt(100, 100, 0, 1)}</CurvePoints></Curve>`;
const system = (curves: string, coords = GOOD_COORDS, axes = GOOD_AXES) => `<CoordSystem>${coords}${axes}<CurvesGraphs>${curves}</CurvesGraphs></CoordSystem>`;
const curve = (name: string, pts = `<Point><PositionScreen X="350" Y="300"/></Point>`) => `<Curve CurveName="${name}"><CurvePoints>${pts}</CurvePoints></Curve>`;

test('golden: engine/digImport', () => {
  const g = new Golden('engine_dig_import');

  const opened = (p: ReturnType<typeof readEngaugeProject>) => {
    if ('error' in p) return p;
    const f = importEngaugeFigure(p);
    return 'error' in f ? f : summarize(f);
  };
  const recordBytes = (bytes: Uint8Array, indices: number[] = [0]) => {
    const input = { dig: b64(bytes) };
    g.add('isEngaugeDocument', input, () => isEngaugeDocument(bytes));
    g.add('countEngaugeFigures', input, () => countEngaugeFigures(bytes));
    for (const systemIndex of indices) {
      g.add('readEngaugeProject', { ...input, systemIndex }, () => readEngaugeProject(bytes, systemIndex));
      g.add('importEngaugeFigure', { ...input, systemIndex }, () => opened(readEngaugeProject(bytes, systemIndex)));
    }
  };
  const record = (text: string, indices: number[] = [0]) => recordBytes(enc(text), indices);
  const xml = (text: string) => g.add('parseXml', { xml: text }, () => parseXml(text));

  // The digImport tests' documents.
  record(makeDig(), [0, 1, -1]);
  record(makeDig({ flat: true }), [0, 1]);
  record(makeDig({ errorReport: true }));
  record(makeDig({ version: null }));
  record(makeDig({ payload: null }));
  record(makeDig({ payload: '' }));
  record(makeDig({ payload: '   \n  ' }));
  record(makeDig({ payload: '!!!not base64!!!' }));
  record(makeDig({ payload: binB64([...FRAME, ...PNG]).replace(/(.{8})/g, '$1\n  ') }));
  record(makeDig({ payload: binB64([...FRAME, ...PNG]).slice(0, -1) }));
  record(makeDig({ scaleX: 'Log', axisPoints: [{ sx: 100, sy: 500, gx: 1, gy: 0 }, { sx: 600, sy: 500, gx: 100, gy: 0 }, { sx: 100, sy: 100, gx: 1, gy: 1 }] }));
  record(makeDig({ scaleY: 'Log', axisPoints: [{ sx: 100, sy: 500, gx: 0, gy: 1 }, { sx: 600, sy: 500, gx: 10, gy: 1 }, { sx: 100, sy: 100, gx: 0, gy: 1000 }] }));
  record(makeDig({ scaleX: 'Log', scaleY: 'Log', axisPoints: [{ sx: 100, sy: 500, gx: 1, gy: 1 }, { sx: 600, sy: 500, gx: 100, gy: 1 }, { sx: 100, sy: 100, gx: 1, gy: 1000 }] }));
  record(makeDig({ scaleX: 'Log' })); // log axis through zero
  record(makeDig({ type: 'Logarithmic' }));
  record(makeDig({ type: '' }));
  record(makeDig({ axisPoints: [] }));
  record(makeDig({ axisPoints: L.slice(0, 2) }));
  record(makeDig({ axisPoints: [L[0]!, L[1]!, { sx: 600, sy: 500, gx: 10, gy: 0 }] })); // no Y pair, collinear
  record(makeDig({ curves: [] }));
  record(makeDig({ curves: [{ name: 'Empty', pts: [] }, { name: 'Two', pts: [[1, 2], [3, 4]] }] }));
  record(makeDig({ systems: 3 }), [0, 1, 2, 3, -1]);
  record(makeDig({ systems: 2, flat: false }), [0, 1]);
  // Four-sided documents mark the X pair themselves.
  record(makeDig({ axisPoints: [
    { sx: 100, sy: 500, gx: 0, gy: 0, xOnly: true }, { sx: 600, sy: 500, gx: 10, gy: 0, xOnly: true },
    { sx: 80, sy: 480, gx: 0, gy: 0 }, { sx: 80, sy: 100, gx: 0, gy: 1 },
  ] }));
  record(makeDig({ axisPoints: [
    { sx: 100, sy: 500, gx: 0, gy: 0, xOnly: true }, { sx: 600, sy: 500, gx: 10, gy: 0, xOnly: true },
    { sx: 80, sy: 480, gx: 0, gy: 0 }, { sx: 80, sy: 100, gx: 0, gy: 1 }, { sx: 300, sy: 300, gx: 4, gy: 0.5 },
  ] }));
  record(makeDig({ axisPoints: [
    { sx: 100, sy: 500, gx: 0, gy: 0, xOnly: true }, { sx: 600, sy: 500, gx: 10, gy: 0, xOnly: true },
    { sx: 80, sy: 480, gx: 0, gy: 0 },
  ] }));
  // Not an L: the general affine case.
  record(makeDig({ axisPoints: [{ sx: 120, sy: 480, gx: 1, gy: 2 }, { sx: 580, sy: 470, gx: 9, gy: 3 }, { sx: 140, sy: 90, gx: 2, gy: 8 }] }));
  record(makeDig({ scaleX: 'Log', scaleY: 'Log', axisPoints: [{ sx: 120, sy: 480, gx: 2, gy: 3 }, { sx: 580, sy: 470, gx: 900, gy: 5 }, { sx: 140, sy: 90, gx: 4, gy: 800 }] }));
  record(makeDig({ axisPoints: [{ sx: 120, sy: 480, gx: 1, gy: 2 }, { sx: 580, sy: 470, gx: 9, gy: 3 }, { sx: 120, sy: 480, gx: 2, gy: 8 }] })); // two on one pixel
  record(makeDig({ axisPoints: [{ sx: 120, sy: 480, gx: 1, gy: 2 }, { sx: 580, sy: 470, gx: 1, gy: 2 }, { sx: 140, sy: 90, gx: 1, gy: 2 }] })); // one value thrice
  record(makeDig({ axisPoints: [{ sx: 100, sy: 500, gx: 5, gy: 2 }, { sx: 600, sy: 500, gx: 15, gy: 2 }, { sx: 100, sy: 100, gx: 5, gy: 7 }] }));
  record(makeDig({ axisPoints: [L[0]!, L[1]!, L[2]!, { sx: 600, sy: 100, gx: 10, gy: 1 }, { sx: 350, sy: 300, gx: 5, gy: 0.5 }] }));
  // Rotated: every matrix entry matters.
  record(makeDig({ axisPoints: [{ sx: 100, sy: 500, gx: 0, gy: 0 }, { sx: 583, sy: 371, gx: 10, gy: 0 }, { sx: 204, sy: 114, gx: 0, gy: 1 }] }));
  // Whole-number axis values must not be read as dates.
  record(makeDig({ axisPoints: [{ sx: 100, sy: 500, gx: 2, gy: 3 }, { sx: 600, sy: 500, gx: 12, gy: 3 }, { sx: 100, sy: 100, gx: 2, gy: 20 }] }));
  record(makeDig({ axisPoints: [{ sx: 100, sy: 500, gx: 1e-7, gy: 0 }, { sx: 600, sy: 500, gx: 3e21, gy: 0 }, { sx: 100, sy: 100, gx: 1e-7, gy: -0.000001 }] }));

  // Polar documents and their theta units.
  const polarPts: Pt[] = [{ sx: 320, sy: 240, gx: 0, gy: 0 }, { sx: 520, sy: 240, gx: 0, gy: 10 }, { sx: 320, sy: 40, gx: 90, gy: 10 }];
  for (const thetaUnits of ['Degrees (DDD.DDDDD)', 'Degrees (DD MM.MM)', 'Degrees (DD MM SS.S)', 'Degrees', 'Radians', 'Gradians', 'Turns', 'Mils', 'degrees', null]) {
    const pts = thetaUnits === 'Radians' ? polarPts.map((p) => ({ ...p, gx: p.gx === 90 ? Math.PI / 2 : p.gx }))
      : thetaUnits === 'Gradians' ? polarPts.map((p) => ({ ...p, gx: p.gx === 90 ? 100 : p.gx }))
      : thetaUnits === 'Turns' ? polarPts.map((p) => ({ ...p, gx: p.gx === 90 ? 0.25 : p.gx })) : polarPts;
    record(makeDig({ type: 'Polar', axisPoints: pts, thetaUnits }));
  }
  record(makeDig({ type: 'Polar', axisPoints: polarPts.slice(1) }));
  record(makeDig({ type: 'Polar', axisPoints: polarPts.slice(0, 2) }));
  record(makeDig({ type: 'Polar', axisPoints: [polarPts[1]!, polarPts[0]!, polarPts[2]!, { sx: 100, sy: 240, gx: 180, gy: 11 }] }));
  record(makeDig({ type: 'Polar', scaleY: 'Log', axisPoints: [{ sx: 320, sy: 240, gx: 0, gy: 0 }, { sx: 420, sy: 240, gx: 0, gy: 10 }, { sx: 320, sy: 40, gx: 90, gy: 100 }] }));
  record(makeDig({ type: 'Polar', axisPoints: [{ sx: 320, sy: 240, gx: 0, gy: 0 }, { sx: 520, sy: 240, gx: 0, gy: 10 }, { sx: 520, sy: 240, gx: 90, gy: 10 }] }));
  record(makeDig({ type: 'Cartesian', thetaUnits: 'Mils' }));

  // The image payload's magic and its search window.
  for (const bytes of [
    [...FRAME, 0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a], [...FRAME, 0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10],
    [...FRAME, 0x47, 0x49, 0x46, 0x38, 0x39, 0x61], [...FRAME, 0x42, 0x4d, 0x36, 0x00, 0x00, 0x00],
    [...FRAME, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06], [...Array(200).fill(0x01), 0x89, 0x50, 0x4e, 0x47],
    [...Array(63).fill(0x01), 0x42, 0x4d], [...Array(64).fill(0x01), 0x42, 0x4d], [...Array(62).fill(0x01), 0x89, 0x50, 0x4e, 0x47],
    [0x42], [0x42, 0x4d], [0xff, 0xd8], [], [0x42, 0x89, 0x50, 0x4e, 0x47],
  ]) {
    record(makeDig({ payload: binB64(bytes) }));
  }
  record(wrap(`<Image Width="640" Height="480"><![CDATA[${binB64(PNG)}]]><![CDATA[${binB64(PNG)}]]></Image>${system(curve('C'))}`));
  record(wrap(`<Image Width="x" Height="480"><![CDATA[${binB64(PNG)}]]></Image>${system(curve('C'))}`));
  record(wrap(`<Image><![CDATA[${binB64(PNG)}]]></Image>${system(curve('C'))}`));
  record(wrap(`<Image Width="640" Height="480">${binB64(PNG)}</Image>${system(curve('C'))}`));
  record(wrap(`<Image Width="640" Height="480"/>${system(curve('C'))}`));
  record(wrap(`<Image Width="640" Height="480"><![CDATA[ ${binB64(PNG).replace(/(.{4})/g, '$1\t\r\n ')} ]]></Image>${system(curve('C'))}`));
  record(wrap(`<Image Width="1e3" Height="0x10"><![CDATA[${binB64(PNG)}]]></Image><Image/>${system(curve('C'))}`));

  // The pre-6.3 binary format, by the NUL in its head only.
  recordBytes(Uint8Array.from([0x00, 0x00, 0x00, 0x0b, 0x45, 0x6e, 0x67]));
  recordBytes(Uint8Array.from([...enc('<?xml version="1.0"?>'), 0, ...enc('<Document/>')]));
  recordBytes(new Uint8Array(0));
  {
    const filler = 'x'.repeat(600);
    record(wrap(`<Notes>${filler}</Notes><Notes>\u0000</Notes>${system(curve('C'))}`));
    const head = enc(wrap(`<Notes>${'y'.repeat(470)}</Notes>${system(curve('C'))}`));
    for (const at of [511, 512]) {
      const b = head.slice();
      b[at] = 0;
      recordBytes(b);
    }
  }
  // Bad UTF-8 and a BOM.
  {
    const good = enc(makeDig());
    const bytes = new Uint8Array(good.length + 1);
    const cut = good.length - 20;
    bytes.set(good.subarray(0, cut), 0);
    bytes[cut] = 0xff;
    bytes.set(good.subarray(cut), cut + 1);
    recordBytes(bytes);
    recordBytes(Uint8Array.from([0xef, 0xbb, 0xbf, ...good]));
    const named = enc(makeDig({ curves: [{ name: 'Kurva \u00e5\u00e4\u00f6 \u4e2d \ud83d\udcc8', pts: [[1, 2]] }] }));
    recordBytes(named);
    const broken = Uint8Array.from([...enc(makeDig({ curves: [{ name: 'AB', pts: [[1, 2]] }] }))]);
    const at = broken.indexOf(0x41, broken.indexOf(enc('CurvesGraphs')[0]!, 300));
    broken[at] = 0xc3;
    recordBytes(broken);
  }
  record(makeDig().replace(/\n/g, '\r\n'));
  record(makeDig().replace(/\n/g, '\r'));

  // Very small units, an L and none; and close values beside a large one on a log axis.
  for (const [ux, uy] of [[1e-13, 1e-15], [1e-9, 1], [1e12, 1e-12]] as const) {
    const at = (sx: number, sy: number, gx: number, gy: number) => ({ sx, sy, gx: gx * ux, gy: gy * uy });
    record(makeDig({ axisPoints: [at(100, 500, 0, 0), at(600, 500, 1, 0), at(100, 100, 0, 1)] }));
    record(makeDig({ axisPoints: [at(150, 400, 0.1, 0.25), at(450, 300, 0.7, 0.5), at(300, 200, 0.4, 0.75)] }));
    record(makeDig({ type: 'Polar', axisPoints: [at(300, 300, 0, 0), at(500, 300, 0, 2), at(300, 200, 90 / ux, 1)] }));
  }
  record(makeDig({ scaleX: 'Log', axisPoints: [{ sx: 100, sy: 500, gx: 1e-6, gy: 0 }, { sx: 150, sy: 500, gx: 1e-5, gy: 0 }, { sx: 850, sy: 100, gx: 1e9, gy: 1 }, { sx: 100, sy: 100, gx: 1e-6, gy: 1 }] }));

  // Points the file did not fully record.
  const rawDig = (axisXml: string, curveXml: string, coords = GOOD_COORDS) =>
    wrap(`<CoordSystem>${coords}<Curve CurveName="Axes"><CurvePoints>${axisXml}</CurvePoints></Curve><CurvesGraphs><Curve CurveName="Curve1"><CurvePoints>${curveXml}</CurvePoints></Curve></CurvesGraphs></CoordSystem>`);
  const GOOD_AXIS_XML = axisPt(100, 500, 0, 0) + axisPt(600, 500, 10, 0) + axisPt(100, 100, 0, 1);
  for (const curveXml of [
    `<Point><PositionScreen X="350"/></Point><Point><PositionScreen X="1" Y="2"/></Point>`,
    `<Point><PositionScreen X="abc" Y="2"/></Point><Point><PositionScreen X="" Y="2"/></Point>`,
    `<Point><PositionScreen X=" 7 " Y="0x1F"/></Point><Point><PositionScreen X="1e2" Y="-.5"/></Point>`,
    `<Point><PositionScreen X="Infinity" Y="2"/></Point><Point><PositionScreen X="1_000" Y="2"/></Point>`,
    `<Point/><Point>text</Point><Point><PositionScreen/></Point>`,
    `<Point><PositionScreen X="1" Y="2"/><PositionScreen X="3" Y="4"/></Point>`,
    `<Point><PositionScreen X="1" X="9" Y="2"/></Point>`,
    `<Point><PositionScreen X="1" Y="2"><@X>8</@X></PositionScreen></Point>`,
    `<Point><PositionScreen Y="2"><@X>8</@X></PositionScreen></Point>`,
    `<Point><PositionScreen Y="2"><@X>8</@X><@X>9</@X></PositionScreen></Point>`,
    `<Point><PositionScreen Y="2"><@X><a/></@X></PositionScreen></Point>`,
    `<Point><PositionScreen X="&#x31;" Y="&#50;"/></Point><Point><PositionScreen X="1&amp;" Y="2"/></Point>`,
    ``,
    `junk text`,
  ]) {
    record(rawDig(GOOD_AXIS_XML, curveXml));
  }
  for (const axisXml of [
    axisPt(100, 500, 0, 0) + axisPt(600, 500, 10, 0) + `<Point><PositionScreen X="100" Y="100"/><PositionGraph X="0"/></Point>`,
    axisPt(100, 500, 0, 0) + axisPt(600, 500, 10, 0) + `<Point><PositionScreen X="100" Y="100"/></Point>` + axisPt(100, 100, 0, 1),
    axisPt(100, 500, 0, 0) + axisPt(600, 500, 10, 0) + `<Point IsXOnly="true">${axisPt(1, 1, 1, 1).slice(7, -8)}</Point>` + axisPt(100, 100, 0, 1),
    GOOD_AXIS_XML.replace(/Point>/g, 'Point >'),
    ``,
  ]) {
    record(rawDig(axisXml, `<Point><PositionScreen X="350" Y="300"/></Point>`));
  }
  // The Axes curve by name, not position.
  record(wrap(`<CoordSystem>${GOOD_COORDS}<Curve CurveName="Other"><CurvePoints>${axisPt(1, 2, 3, 4)}</CurvePoints></Curve>${GOOD_AXES}<CurvesGraphs>${curve('C')}</CurvesGraphs></CoordSystem>`));
  record(wrap(`<CoordSystem>${GOOD_COORDS}<Curve><CurvePoints>${axisPt(1, 2, 3, 4)}</CurvePoints></Curve><CurvesGraphs>${curve('C')}</CurvesGraphs></CoordSystem>`));
  record(wrap(`<CoordSystem>${GOOD_COORDS}${GOOD_AXES}${GOOD_AXES.replace(/100, 100|X="100" Y="100"/, 'X="100" Y="90"')}<CurvesGraphs>${curve('C')}</CurvesGraphs></CoordSystem>`));
  record(wrap(`<CoordSystem>${GOOD_COORDS}${GOOD_AXES}<CurvesGraphs><Curve><CurvePoints><Point><PositionScreen X="1" Y="2"/></Point></CurvePoints></Curve>${curve('')}</CurvesGraphs></CoordSystem>`));
  record(wrap(`<CoordSystem>${GOOD_COORDS}${GOOD_AXES}<CurvesGraphs>${curve('A')}</CurvesGraphs><CurvesGraphs>${curve('B')}</CurvesGraphs></CoordSystem>`));
  record(wrap(`<CoordSystem>${GOOD_COORDS}${GOOD_AXES}<CurvesGraphs>plain</CurvesGraphs></CoordSystem>`));
  record(wrap(`<CoordSystem>${GOOD_COORDS}${GOOD_AXES}<CurvesGraphs></CurvesGraphs></CoordSystem>`));

  // Document structure: what is missing, repeated or oddly shaped.
  for (const text of [
    `<?xml version="1.0"?><Other/>`,
    `<?xml version="1.0"?><Document/>`,
    `<?xml version="1.0"?><Document></Document>`,
    `<?xml version="1.0"?><Document>text only</Document>`,
    `<?xml version="1.0"?><Document VersionNumber="6.3"/>`,
    `<Document VersionNumber="6.3"><Coords TypeString="Cartesian"/></Document>`,
    `<Document><Coords/></Document>`,
    `<Document><Coords>x</Coords>${GOOD_AXES}<CurvesGraphs>${curve('C')}</CurvesGraphs></Document>`,
    `<Document><CoordSystem/></Document>`,
    `<Document><CoordSystem></CoordSystem><CoordSystem>${GOOD_COORDS}</CoordSystem></Document>`,
    `<Document><CoordSystem>text</CoordSystem></Document>`,
    `<Document><CoordSystem>${GOOD_COORDS}</CoordSystem>${GOOD_COORDS}</Document>`,
    `<Document><Coords TypeString="Polar"/><CoordSystem>${GOOD_COORDS}${GOOD_AXES}</CoordSystem></Document>`,
    `<Document><CoordSystem><Coords TypeString="Cartesian"/><Coords TypeString="Polar"/>${GOOD_AXES}</CoordSystem></Document>`,
    `<Document A="1"/><Document B="2"/>`,
    `<ErrorReport><Document VersionNumber="9">${system(curve('C'))}</Document></ErrorReport>`,
    `<ErrorReport>just text</ErrorReport>`,
    `<ErrorReport/>`,
    `<ErrorReport><Document/></ErrorReport>`,
    `<Document VersionNumber="1"/><ErrorReport><Document VersionNumber="2">${system(curve('C'))}</Document></ErrorReport>`,
    `<Document VersionNumber="a" VersionNumber="b">${system(curve('C'))}</Document>`,
    `<Document VersionNumber="">${system(curve('C'))}</Document>`,
    `<Document VersionNumber='single'>${system(curve('C'))}</Document>`,
    `<Document VersionNumber = " spaced ">${system(curve('C'))}</Document>`,
    `<Document><@VersionNumber>child</@VersionNumber>${system(curve('C'))}</Document>`,
    `<Document><@VersionNumber/><@VersionNumber>b</@VersionNumber>${system(curve('C'))}</Document>`,
    `<Document><@VersionNumber><x/></@VersionNumber>${system(curve('C'))}</Document>`,
    `<Document VersionNumber="1"><@VersionNumber>child</@VersionNumber>${system(curve('C'))}</Document>`,
    `<Document>${system(curve('C'), '<Coords TypeString="Polar"/>')}</Document>`,
    `<Document>${system(curve('C'), '<Coords TypeString="Cartesian" ScaleXThetaString="log" ScaleYRadiusString="Log"/>')}</Document>`,
    `<Document>${system(curve('C'), '<Coords TypeString="Cartesian" ScaleXThetaString="Log"><@ScaleYRadiusString>Log</@ScaleYRadiusString></Coords>')}</Document>`,
    `<Document>${system(curve('C'), '<Coords TypeString="Polar" UnitsThetaString="Turns"/>', `<Curve CurveName="Axes"><CurvePoints>${axisPt(320, 240, 0, 0)}${axisPt(520, 240, 0, 10)}${axisPt(320, 40, 0.25, 10)}</CurvePoints></Curve>`)}</Document>`,
  ]) {
    record(text, [0, 1]);
  }
  record(wrap(system(curve('C')) + system(curve('D')) + system(curve('E'), '<Coords TypeString="Hex"/>')), [0, 1, 2, 3]);

  // isEngaugeDocument's two sniffs, and the 1024-byte head.
  for (const text of [
    `<!DOCTYPE engauge>`, `<!doctype   ENGAUGE>`, `<!DOCTYPE\n\tengauge>`, `<!DOCTYPEengauge>`,
    `<Document VersionNumber="1">`, `<Document a="b" VersionNumber=x>`, `<Document\nVersionNumber=>`, `<DocumentVersionNumber=>`,
    `<Document a>VersionNumber=`, `<document VersionNumber="1">`, `<?xml?><Other/>`, `PK\u0003\u0004`, ``,
    `${' '.repeat(1000)}<!DOCTYPE engauge>`, `${' '.repeat(1020)}<!DOCTYPE engauge>`, `${' '.repeat(1006)}<!DOCTYPE engauge>`,
    `${' '.repeat(1007)}<!DOCTYPE engauge>`, `\u00e5${' '.repeat(1004)}<!DOCTYPE engauge>`,
  ]) {
    g.add('isEngaugeDocument', { dig: b64(enc(text)) }, () => isEngaugeDocument(enc(text)));
  }

  // XML the parser refuses, or reads leniently, inside a real document.
  const S = system(curve('C'));
  for (const text of [
    wrap(S).replace('</Document>', ''),
    wrap(S) + '</Document></Extra>',
    wrap(S) + '</Document><Late/>',
    wrap(S) + '</Document><![CDATA[x]]>',
    wrap(S) + '</Document>text<![CDATA[x]]>',
    wrap(S) + '</Document>text<?pi x?>',
    wrap(S) + '</Document><?pi x?>',
    wrap(S) + '</Document>trailing',
    wrap(S).replace('<CoordSystem>', '<CoordSystem'),
    wrap(S).replace('</CoordSystem>', '</CoordSystem'),
    wrap(S).replace('</CoordSystem>', '</Wrong>'),
    wrap(S) + '<!-- unclosed',
    wrap(S) + '<!-- closed -->',
    wrap(`<!-- c -->${S}<!---->`),
    wrap(S, '<?xml version="1.0"'),
    wrap(S, '<?xml version="1.1"?>'),
    wrap(S, '<?xml version="1.1" ?><!DOCTYPE engauge [<!ENTITY t "a\u0001b">]>').replace('CurveName="C"', 'CurveName="&#1;&#x1F;&#9;&t;"'),
    wrap(S, '<?xml?>'),
    wrap(S, '<?xml version="1.0"?><?xml-stylesheet href="a"?>'),
    wrap(S, ''),
    wrap(S, '  \n  '),
    wrap(S, 'leading text'),
    wrap(S, '<!DOCTYPE engauge><!DOCTYPE engauge>'),
    wrap(S, '<!DOCUMENT engauge>'),
    wrap(S, '<!DOCTYPE engauge'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY name "Kurva"> ]>').replace('CurveName="C"', 'CurveName="&name; &unknown; &amp;&lt;&gt;&quot;&apos; &#65; &#x42; &#0; &#xD800; &#-1; & ;"'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY a "1"> <!ENTITY a "2"> ]>').replace('CurveName="C"', 'CurveName="&a;"'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY a \'single\'> ]>').replace('CurveName="C"', 'CurveName="&a;&a;"'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY a "x&amp;y"> ]>').replace('CurveName="C"', 'CurveName="&a;"'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY x SYSTEM "file:///etc/passwd"> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY x system "f"> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY % p "f"> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY 1x "f"> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY a:b:c "f"> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY a:b "f"> ]>').replace('CurveName="C"', 'CurveName="&a:b;"'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY x f> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY x "unterminated> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!ENTITY x "a"b"> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!ELEMENT Document ANY> <!ELEMENT a EMPTY> <!ELEMENT b (#PCDATA)> <!ATTLIST b c CDATA #IMPLIED> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!ELEMENT 9 ANY> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!ELEMENT b (#PCDATA> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!ELEMENT b junk> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!NOTATION n SYSTEM "x"> <!NOTATION m PUBLIC "p" "s"> <!NOTATION o PUBLIC "p"> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!NOTATION n SYSTEM ""> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!NOTATION n OTHER "x"> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!NOTATION n PUBLIC x> ]>'),
    wrap(S, '<!DOCTYPE engauge [ <!-- a comment with <!ENTITY inside> --> <!ENTITY z "zed"> ]>').replace('CurveName="C"', 'CurveName="&z;"'),
    wrap(S, '<!DOCTYPE engauge [ <?pi?> ]>'),
    wrap(S, '<!DOCTYPE engauge <!ENTITY a "b">>'),
    wrap(S.replace('CurveName="C"', 'CurveName="a > b"')),
    wrap(S.replace('CurveName="C"', "CurveName='a \" b'")),
    wrap(S.replace('CurveName="C"', 'CurveName="tab\there"\tOther="x"')),
    wrap(S.replace('CurveName="C"', 'CurveName="  padded  "')),
    wrap(S.replace('CurveName="C"', 'CurveName="line\nbreak"')),
    wrap(S.replace('CurveName="C"', 'CurveName=unquoted')),
    wrap(S.replace('CurveName="C"', 'CurveName')),
    wrap(S.replace('CurveName="C"', 'CurveName="first" CurveName="second"')),
    wrap(S.replace('CurveName="C"', 'CurveName="x"y="z"')),
    wrap(S.replace('CurveName="C"', 'CurveName="unclosed')),
    wrap(S.replace('<Curve ', '<Curve\t')),
    wrap(S.replace('<Curve ', '<Curve\n')),
    wrap(S.replace('<CurvesGraphs>', '<CurvesGraphs >')),
    wrap(S.replace('</CurvesGraphs>', '</ CurvesGraphs >')),
    wrap(S.replace('<CurvesGraphs>', '<CurvesGraphs/>')),
    wrap(S.replace('<CurvesGraphs>', '<CurvesGraphs />')),
    wrap(S.replace('<Point>', '<Point/ >')),
    wrap(S.replace('<Point>', '<#text/>')),
    wrap(S.replace('<Point>', '<#text>')),
    wrap(S.replace('<Point>', '<#cdata>')),
    wrap(S.replace('<Point>', '<__proto__>')),
    wrap(S.replace('<Point>', '<constructor/>')),
    wrap(S.replace('</Point>', '</prototype>')),
    wrap(S.replace('<Point>', '<toString>').replace('</Point>', '</toString>')),
    wrap(S.replace('<Point>', '<hasOwnProperty/><Point>')),
    wrap(S.replace('<Point>', '<!xml><Point>')),
    wrap(S.replace('CurveName="C"', 'CurveName="&lt;script&gt;"')),
    wrap(S.replace('<CurvesGraphs>', '<CurvesGraphs><![CDATA[raw <b>]]>')),
    wrap(S.replace('<CurvesGraphs>', '<CurvesGraphs><![CDATA[ unclosed')),
    wrap(S.replace('<CurvesGraphs>', '<CurvesGraphs><![]]>')),
    wrap(S.replace('<CurvesGraphs>', '<CurvesGraphs><![X[y]]>')),
    wrap(S).replace('<Document VersionNumber="11.0">', '<Document VersionNumber="11.0" '),
    wrap(S).replace('<Document VersionNumber="11.0">', '<'),
    wrap(S) + '<',
    wrap(S) + '<a',
    wrap(S) + '</',
    wrap(S) + '<?',
    wrap(S) + '<!',
    wrap(S) + '<![',
    wrap('<a>'.repeat(98) + S + '</a>'.repeat(98)),
    wrap('<a>'.repeat(99) + S + '</a>'.repeat(99)),
    wrap('<a>'.repeat(100) + '</a>'.repeat(100)),
    wrap('<a>'.repeat(101) + '</a>'.repeat(101)),
  ]) {
    record(text);
  }
  // Entities that is-unsafe blocks are left as written; the ones it allows are replaced.
  for (const value of [
    'plain', '<script>', '<SCRIPT ', '</script >', 'java\tscript:', 'j a v a s c r i p t :', 'javascript', 'vbscript :', 'VBScript:',
    'data: text/html', 'data:image/svg+xml', 'data:application/xhtml', 'data:text/plain', 'onload=', 'x onclick =1', 'onx=', 'on=',
    'one two', 'bonus=', 'on' + 'a'.repeat(30) + '=', 'on' + 'a'.repeat(31) + '=', 'style="x:expression(', 'style' + 'y'.repeat(21) + 'expression(',
    '<object>', '<embed/', '<base ', '<basex', '<meta http-equiv=refresh', 'srcdoc =', '<iframe>', '<form ', '<formx', '<![CDATA[', ']]>', '<?xml ',
    '<?xml-', '<?xmlx', '<?php', '<?ASP', '<!DOCTYPE', '<!doctype[', '<!DOCTYPEx', 'SYSTEM  "x', 'xSYSTEM "x', 'PUBLIC \'p', 'PUBLIC', '<!ENTITY ',
    '<!ENTITY%', 'xmlns=', 'xmlns:a=', 'xmlns : a =', 'xmlns:' + 'a'.repeat(41) + '=', 'axmlns=', '<!--', '-->', '?>', 'a?b>',
  ]) {
    const q = value.includes('"') ? "'" : '"';
    record(wrap(S, `<!DOCTYPE engauge [ <!ENTITY v ${q}${value}${q}> ]>`).replace('CurveName="C"', 'CurveName="&v;"'));
  }

  // Seeded documents: random calibrations, curves and systems.
  const rand = rng(20261222);
  const r = (lo: number, hi: number) => lo + (hi - lo) * rand();
  const round = (v: number, d = 3) => Math.round(v * 10 ** d) / 10 ** d;
  for (let k = 0; k < 120; k++) {
    const kind = Math.floor(rand() * 6);
    const logX = rand() < 0.25;
    const logY = rand() < 0.25;
    const vx = () => (logX ? round(10 ** r(-3, 4), 6) : round(r(-50, 50)));
    const vy = () => (logY ? round(10 ** r(-3, 4), 6) : round(r(-50, 50)));
    let axisPoints: Pt[];
    let type = 'Cartesian';
    let thetaUnits: string | null = 'Degrees (DDD.DDDDD)';
    const sx0 = round(r(50, 150), 1);
    const sy0 = round(r(400, 550), 1);
    if (kind === 0) {
      const [x0, x1, y0, y1] = [vx(), vx(), vy(), vy()];
      axisPoints = [{ sx: sx0, sy: sy0, gx: x0, gy: y0 }, { sx: round(r(450, 650), 1), sy: round(sy0 + r(-30, 30), 1), gx: x1, gy: y0 }, { sx: round(sx0 + r(-30, 30), 1), sy: round(r(50, 150), 1), gx: x0, gy: y1 }];
    } else if (kind === 1) {
      axisPoints = Array.from({ length: 3 }, () => ({ sx: round(r(0, 640), 1), sy: round(r(0, 480), 1), gx: vx(), gy: vy() }));
    } else if (kind === 2) {
      const [x0, x1, y0, y1] = [vx(), vx(), vy(), vy()];
      axisPoints = [
        { sx: sx0, sy: sy0, gx: x0, gy: y0, xOnly: true }, { sx: round(r(450, 650), 1), sy: sy0, gx: x1, gy: y0, xOnly: true },
        { sx: round(sx0 - r(0, 20), 1), sy: round(sy0 - r(0, 20), 1), gx: x0, gy: y0 }, { sx: round(sx0 - r(0, 20), 1), sy: round(r(50, 150), 1), gx: x0, gy: y1 },
      ];
    } else if (kind === 3) {
      const [x0, x1, y0, y1] = [vx(), vx(), vy(), vy()];
      axisPoints = [
        { sx: sx0, sy: sy0, gx: x0, gy: y0 }, { sx: round(r(450, 650), 1), sy: sy0, gx: x1, gy: y0 }, { sx: sx0, sy: round(r(50, 150), 1), gx: x0, gy: y1 },
        ...Array.from({ length: 1 + Math.floor(rand() * 3) }, () => ({ sx: round(r(0, 640), 1), sy: round(r(0, 480), 1), gx: vx(), gy: vy() })),
      ];
    } else {
      type = 'Polar';
      thetaUnits = [null, 'Degrees (DDD.DDDDD)', 'Radians', 'Gradians', 'Turns'][Math.floor(rand() * 5)]!;
      const rr = logY ? () => round(10 ** r(-1, 3), 6) : () => round(r(0.5, 100));
      axisPoints = [{ sx: round(r(250, 350), 1), sy: round(r(200, 280), 1), gx: round(r(0, 3)), gy: 0 }];
      for (let n = 0; n < 2 + Math.floor(rand() * 2); n++) axisPoints.splice(Math.floor(rand() * (axisPoints.length + 1)), 0, { sx: round(r(0, 640), 1), sy: round(r(0, 480), 1), gx: round(r(0, 6)), gy: rr() });
      if (rand() < 0.1) axisPoints = axisPoints.filter((p) => p.gy !== 0);
    }
    const curves = Array.from({ length: Math.floor(rand() * 3) }, (_, c) => ({
      name: rand() < 0.1 ? `Series & ${c}`.replace('&', '&amp;') : `S${c}`,
      pts: Array.from({ length: Math.floor(rand() * 5) }, () => [round(r(-20, 660), 2), round(r(-20, 500), 2)] as [number, number]),
    }));
    const systems = rand() < 0.2 ? 2 + Math.floor(rand() * 2) : 1;
    record(makeDig({ type, axisPoints, curves, thetaUnits, systems, scaleX: logX ? 'Log' : 'Linear', scaleY: logY ? 'Log' : 'Linear', flat: systems === 1 && rand() < 0.15, errorReport: rand() < 0.1 }), systems > 1 ? [0, systems - 1] : [0]);
  }

  // The XML layer on its own: fixed shapes, then seeded fragments built from the tokens that steer the parser.
  for (const text of [
    '', 'plain text', '<a/>', '<a></a>', '<a>t</a>', '<a> t </a>', '<a b="1"/>', '<a b="1">t</a>', '<a><b/><b/></a>', '<a><b>1</b><b>2</b><b/></a>',
    '<a>x<b/>y</a>', '<a>x<!-- c -->y</a>', '<a><![CDATA[]]></a>', '<a><![CDATA[ c ]]></a>', '<a><![CDATA[c]]>t</a>', '<a><![CDATA[1]]><![CDATA[2]]></a>',
    '<a b="1"><![CDATA[c]]></a>', '<?xml version="1.0"?>', '<?xml?>', '<?pi a="1" b?><r/>', '<a><?pi?></a>', '<a><#text/></a>', '<a><#text/><#text/></a>',
    '<a>t<#text/></a>', '<a><#text/>t</a>', '<a><#text/ ></a>', '</a>', '</a><b/>', '</a>t</b>', '<a></a></a>t<![CDATA[x]]>', '<a></a></a><![CDATA[x]]>',
    '<a></a></a><?p?>', '<a></a></a>t<?p?>', '<a b="&amp;&lt;"/>', '<a>&amp;&#38;&#x26;</a>', '<a>&unknown;</a>', '<a>&;</a>', '<a>&' + 'x'.repeat(40) + ';</a>',
    '<a>&#65;&#x41;&#0;&#x0;&#1;&#9;&#10;&#13;&#31;&#32;&#xD800;&#xDFFF;&#x10FFFF;&#x110000;&#-5;&#+7;&# 7;&#x 7;&#0x7;&#xx7;&#;&#x;</a>',
    '<?xml version="1.1"?><a>&#1;&#31;</a>', '<?xml version="1.10"?><a>&#1;</a>', '<?xml version=" 1.1 "?><a>&#1;</a>', '<?xml version="0"?><a>&#1;</a>',
    '<a b=\'1\' c="2" d = "3" e="4"f="5" g h="" i=\'"\' j="\'">t</a>', '<a\tb="1"\tc="\t2\t"/>', '<a b="1" b="2"/>', '<a @b="1"/>', '<a b="1"><@b>2</@b></a>',
    '<a><@b>2</@b></a>', '<a :@="1"/>', '<:@>x</:@>', '<:@ a="1">x</:@>', '<a><:@/></a>', '<a>t</a><b>u</b>', '<a/><a/>', '<a>t</a>trailing', 'leading<a/>',
    '<a><b>1</b>text<b>2</b></a>', '<a b="1"></a>', '<a b="1"> </a>', '<a b="1">&amp;</a>', '<a>&#x20;</a>', '<a> &#x20; </a>', '<toString/>', '<valueOf>1</valueOf>',
    '<__defineGetter__ a="1"/>', '<a></toString>', '<a></constructor>', '<a b="1"/ >', '<a/ b="1">', '<a//>', '<a/b/>', '<a / >', '<a\n/>', '<a\r\nb="1"/>',
    '<a\rb="1"/>', '<a>\r\n</a>', '<a>x\ry</a>', '<1/>', '<1>a</1><2>b</2>', '<a><1/><b/><0/></a>', '< a/>', '<>x</>', '<a x="1>2"/>', "<a x='1>2'/>",
    '<a x="unclosed/>', '<!-- only -->', '<!--a--><b/>', '<!---->', '<!-- - -- --->', '<a><!-- x --></a>', '<!DOCTYPE r><r/>', '<!DOCTYPE r [ ]><r/>',
    '<!DOCTYPE r [<!ENTITY e "v">]><r a="&e;">&e;</r>', '<!DOCTYPE r [<!ENTITY e "<b>">]><r>&e;</r>', '<!DOCTYPE r [<!ENTITY e "">]><r>&e;</r>',
    '<!DOCTYPE r [<!ENTITY e " ">]><r>&e;</r>', '<!DOCTYPE r [<!ENTITY e "x">]><r>&e;&e;</r><!DOCTYPE s>', '<r/><!DOCTYPE r [<!ENTITY e "x">]><r>&e;</r>',
    '<!DOCTYPE r [<!ENTITY amp "AMP">]><r>&amp;</r>', '<!DOCTYPE r [<!ENTITY lt "<">]><r>&lt;</r>', '<!DOCTYPE r [<!ENTITY e\t"tab">]><r>&e;</r>',
    '<!DOCTYPE r [<!ENTITY\ne\n"nl"\n>]><r>&e;</r>', '<!DOCTYPE r [<!ENTITY e"q">]><r>&e;</r>', '<!DOCTYPE r [<!ENTITY é "accent">]><r>&é;</r>',
    '<!DOCTYPE r [<!ENTITY e "x">>]><r>&e;</r>', '<!DOCTYPE r [<!ENTITY e "x"> junk ]><r/>', '<!DOCTYPE r [ <!ENTITY e "x" junk> ]><r>&e;</r>',
    '<!DOCTYPE r [<![CDATA[x]]>]><r/>', '<!DOCTYPE r <!--c--> ><r/>', '<!DOCTYPE r [<!-- > -->]><r/>', '<!DOCTYPE r [<!-- -> -->]><r/>', '<!DOCTYPE r [<!--->]><r/>',
    '<!DOCTYPE r [<!ELEMENT r EMPTYX>]><r/>', '<!DOCTYPE r [<!ELEMENT r ANYTHING>]><r/>', '<!DOCTYPE r [<!ELEMENT r>]><r/>', '<!DOCTYPE r [<!ELEMENT a:b ANY>]><r/>',
    '<!DOCTYPE r [<!ELEMENT :a ANY>]><r/>', '<!DOCTYPE r [<!ATTLIST r a CDATA "x>">]><r/>', '<!DOCTYPE r [<!NOTATION n PUBLIC "p">]><r/>', '<!DOCTYPE r [<!NOTATION 1n SYSTEM "x">]><r/>',
    '<!DOCTYPE r [<!NOTATION n system "x">]><r/>', '<!DOCTYPE r [<!NOTATION n SYSTEM \'x\'>]><r/>', '<!DOCTYPE r [<!NOTATION n SYSTEM "x>]><r/>', '<!DOCTYPE', '<!DOCTYPE r',
    '<!DOCTYPE r [', '<!Doctype r><r/>', '<!DOCTYPEr><r/>', '<!DOCTYPE r [<!ENTITY e "a&#65;">]><r>&e;</r>', '<!DOCTYPE r [<!ENTITY e "' + 'v'.repeat(20) + '">]><r>' + '&e;'.repeat(6000) + '</r>',
    '<!DOCTYPE r [<!ENTITY e "' + 'v'.repeat(20) + '">]><r a="' + '&e;'.repeat(3000) + '">' + '&e;'.repeat(3000) + '</r>', '<a>' + '&amp;'.repeat(100) + '</a>',
    '<!DOCTYPE r [<!ENTITY e "' + 'v'.repeat(105) + '">]><r>' + '&e;'.repeat(1000) + '</r>', '<!DOCTYPE r [<!ENTITY e "' + 'v'.repeat(105) + '">]><r>' + '&e;'.repeat(1001) + '</r>',
    '<a b="&#x41;&#0;">&#1;</a>', '<a>\u00e5\u4e2d\ud83d\udcc8</a>', '<\u00e5 \u00e4="\u00f6">\ud83d\udcc8</\u00e5>', '<a>\u00a0x\u00a0</a>', '<a>\u3000x\ufeff</a>', '<a\u00a0b="1"/>',
    '<a>' + '<b>'.repeat(100) + '</b>'.repeat(100) + '</a>', '<a>' + '<b>'.repeat(101) + '</b>'.repeat(101) + '</a>', '<a>' + '<b/>'.repeat(150) + '</a>',
    '<!a>x</!a>', '<!ELEMENT>x</!ELEMENT>', '<!x/>', '<a><![CDATA[x]]]></a>', '<a><![CDATA[<![CDATA[x]]>]]></a>', '<a b="1" b="2" c=\'3\'/>',
  ]) {
    xml(text);
  }
  // The entity limits, on small documents so the data stays small.
  for (const text of [
    '<!DOCTYPE r [ <!ENTITY big "' + 'x'.repeat(10001) + '"> ]><r CurveName="C"/>',
    '<!DOCTYPE r [ <!ENTITY big "' + 'x'.repeat(10000) + '"> ]><r CurveName="C"/>'.replace('CurveName="C"', 'CurveName="&big;"'),
    '<!DOCTYPE r [ <!ENTITY big "' + 'x'.repeat(9000) + '"> ]><r CurveName="C"/>'.replace('CurveName="C"', 'CurveName="' + '&big;'.repeat(11) + '"'),
    '<!DOCTYPE r [ <!ENTITY big "' + 'x'.repeat(9000) + '"> ]><r CurveName="C"/>'.replace('CurveName="C"', 'CurveName="' + '&big;'.repeat(12) + '"'),
    '<!DOCTYPE r [ ' + Array.from({ length: 1000 }, (_, k) => `<!ENTITY e${k} "v">`).join('') + ' ]><r CurveName="C"/>',
    '<!DOCTYPE r [ ' + Array.from({ length: 1001 }, (_, k) => `<!ENTITY e${k} "v">`).join('') + ' ]><r CurveName="C"/>',
    '<!DOCTYPE r [ ' + Array.from({ length: 1001 }, (_, k) => `<!ENTITY e${k} "&v;">`).join('') + ' ]><r CurveName="C"/>',
  ]) {
    xml(text);
  }
  const TOKENS = [
    '<', '>', '/', '</', '/>', 'a', 'b', 'Doc', ' ', '\t', '\n', '\r\n', '\r', '=', '"', "'", 'x="1"', "y='2'", '<a>', '</a>', '<b/>', '<a x="1">', 't', '  text  ',
    '<!--', '-->', '<![CDATA[', ']]>', '<?xml version="1.0"?>', '<?', '?>', '&amp;', '&lt;', '&#0;', '&#65;', '&#1;', '&e;', '&', ';', '<!DOCTYPE r [<!ENTITY e "E">]>',
    '<!DOCTYPE', '[', ']', '<!ENTITY', '<#text/>', '<@a>v</@a>', '<!', '<!-', '#', '@', ':', '<toString>', '</toString>', '<__proto__>', '\u00e5',
  ];
  const frand = rng(4242);
  for (let k = 0; k < 900; k++) {
    const n = 1 + Math.floor(frand() * 14);
    let text = '';
    for (let t = 0; t < n; t++) text += TOKENS[Math.floor(frand() * TOKENS.length)];
    xml(text);
    if (k % 3 === 0) {
      const wrapped = `<r>${text}</r>`;
      xml(wrapped);
    }
  }

  g.write();
});
