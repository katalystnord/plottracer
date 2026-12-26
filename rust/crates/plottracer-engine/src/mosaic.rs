//! A mosaic's tiles put in order: which column each stands in, or which row where the chart lies down. A tile is its
//! four edges, as measured; nothing is scaled to add up. Cases: docs/v3.3-mosaic-cases.md.

/// A whole tile of a series, its edges in pixels and as the axes read them.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub series: usize,
    pub tuple: usize,
    /// x0, y0, x1, y1 on the picture, each pair in order.
    pub px: [f64; 4],
    /// The axes' readings: x from, x to, y from, y to, each pair in order.
    pub x: (f64, f64),
    pub y: (f64, f64),
    /// The name of its column, where one was given.
    pub name: Option<String>,
}

/// One column, or one row of a chart lying down, and the tiles in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    pub name: Option<String>,
    /// Its two sides along the axis the strips stand on, in pixels.
    pub px: (f64, f64),
    pub tiles: Vec<Tile>,
}

impl Strip {
    /// Its extent on that axis, as its first tile was measured.
    pub fn extent(&self, lying: bool) -> (f64, f64) {
        self.tiles.first().map_or((f64::NAN, f64::NAN), |t| if lying { t.y } else { t.x })
    }

    pub fn of_series(&self, series: usize) -> Option<&Tile> {
        self.tiles.iter().find(|t| t.series == series)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mosaic {
    /// The strips are rows.
    pub lying: bool,
    pub strips: Vec<Strip>,
}

impl Mosaic {
    /// What a strip is called.
    pub fn noun(&self) -> &'static str {
        if self.lying { "Row" } else { "Column" }
    }
}

fn sides(t: &Tile, lying: bool) -> (f64, f64) {
    if lying { (t.px[1], t.px[3]) } else { (t.px[0], t.px[2]) }
}

/// The tiles in strips along one axis, and how far their sides stand from their strip's, in all.
fn in_strips(tiles: &[Tile], lying: bool) -> (Vec<Strip>, f64) {
    let mut order: Vec<&Tile> = tiles.iter().collect();
    let middle = |t: &Tile| { let s = sides(t, lying); s.0 + s.1 };
    order.sort_by(|a, b| middle(a).total_cmp(&middle(b)));
    let (mut strips, mut off) = (Vec::<Strip>::new(), 0.0);
    for t in order {
        let (a, b) = sides(t, lying);
        match strips.last_mut() {
            // its middle is inside the strip, and the strip's inside it
            Some(s) if { let (m, n) = ((a + b) / 2.0, (s.px.0 + s.px.1) / 2.0); m > s.px.0 && m < s.px.1 && n > a && n < b } => {
                off += (a - s.px.0).abs() + (b - s.px.1).abs();
                s.tiles.push(t.clone());
            }
            _ => strips.push(Strip { name: None, px: (a, b), tiles: vec![t.clone()] }),
        }
    }
    for s in &mut strips {
        s.tiles.sort_by_key(|t| (t.series, t.tuple));
        s.name = s.tiles.iter().find_map(|t| t.name.clone());
    }
    (strips, off / tiles.len().max(1) as f64)
}

/// The chart's strips, from the left, or from the top where it lies down: whichever way the tiles line up.
pub fn arrange(tiles: &[Tile]) -> Mosaic {
    let ((columns, across), (rows, down)) = (in_strips(tiles, false), in_strips(tiles, true));
    // tiles that share no strip at all line up perfectly and say nothing
    let shared = |s: &[Strip]| s.iter().any(|s| s.tiles.len() > 1);
    let lying = shared(&rows) && (!shared(&columns) || down + 1.0 < across);
    Mosaic { lying, strips: if lying { rows } else { columns } }
}

/// A printed word and its box: x0, y0, x1, y1.
pub type Word = (String, [f64; 4]);

/// The names printed along a mosaic's strips: of the two sides given, the words of the line nearest the tiles, each at
/// the strip it stands at. A line of numbers is an axis, not names. All None where neither side has names.
pub fn strip_names(m: &Mosaic, sides: [&[Word]; 2]) -> Vec<Option<String>> {
    // along the strips' axis, and away from the tiles
    let along = |b: &[f64; 4]| if m.lying { (b[1], b[3]) } else { (b[0], b[2]) };
    let off = |b: &[f64; 4]| if m.lying { (b[0], b[2]) } else { (b[1], b[3]) };
    let Some(edge) = m.strips.iter().flat_map(|s| &s.tiles).map(|t| off(&t.px)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) else { return Vec::new() };
    let read = |words: &[Word]| -> Vec<Option<String>> {
        let away = |w: &Word| { let o = off(&w.1); (o.0 - edge.1).max(edge.0 - o.1).max(0.0) };
        let words: Vec<&Word> = words.iter().filter(|w| !w.0.trim().is_empty()).collect();
        let Some(near) = words.iter().map(|w| away(w)).reduce(f64::min) else { return vec![None; m.strips.len()] };
        let mut sizes: Vec<f64> = words.iter().map(|w| w.1[3] - w.1[1]).collect();
        sizes.sort_by(f64::total_cmp);
        let size = sizes[sizes.len() / 2];
        let mut line: Vec<&&Word> = words.iter().filter(|w| away(w) <= near + 0.75 * size).collect();
        line.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        let numbers = line.iter().filter(|w| w.0.trim().trim_end_matches('%').replace(',', ".").parse::<f64>().is_ok()).count();
        if 2 * numbers > line.len() {
            return vec![None; m.strips.len()];
        }
        m.strips
            .iter()
            .map(|s| {
                let own = line.iter().filter(|w| { let a = along(&w.1); let c = (a.0 + a.1) / 2.0; c > s.px.0 && c < s.px.1 });
                let name = own.map(|w| w.0.trim()).collect::<Vec<_>>().join(" ");
                (!name.is_empty()).then_some(name)
            })
            .collect()
    };
    let (a, b) = (read(sides[0]), read(sides[1]));
    let count = |n: &[Option<String>]| n.iter().flatten().count();
    if count(&b) > count(&a) { b } else { a }
}
