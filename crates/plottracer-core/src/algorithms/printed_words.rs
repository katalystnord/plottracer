//! Words printed in a plot are no part of its series: their letters are taken out of a picture before its series are
//! looked for. Cases: docs/v3.8-word-cases.md.

use super::plot_grid::Area;

/// This far from the paper is ink, by the channel that differs most.
const INK: i32 = 24;
/// A letter can stand this far out of the box its row was read in, in heights of the box.
const OUT: f64 = 0.25;
/// Words this far apart on one row, in heights of a box, are of one row of print.
const SPACE: f64 = 1.5;
/// Of a letter that touches something outside its row, this much is in it.
const MOSTLY: f64 = 0.85;
/// The middle of a letter, a comma or an accent is no further than this over or under the letters, in their height.
const OFF: f64 = 0.2;
/// The space between a marker and the name beside it, in heights of the box; letters stand closer.
const APART: f64 = 0.2;

/// Whether what was read is a word or a number, and not a row of markers taken for one. A name can be read together with the
/// marker right before it, where it has letters enough to be sure of.
pub fn is_word(text: &str) -> bool {
    let name = text.trim_start_matches(|c: char| !c.is_ascii() && !c.is_alphanumeric());
    let text = if name.chars().filter(char::is_ascii_alphabetic).count() >= 3 { name } else { text };
    let of: Vec<char> = text.chars().filter(|c| c.is_alphanumeric()).collect();
    let like_markers = |c: &char| "oOxX0vVlI1".contains(*c);
    // print, that is: a marker beside or among them is read as a sign no plot has in its words
    let print = |c: char| c.is_whitespace() || c.is_ascii_alphanumeric() || (c.is_alphanumeric() && !"Ωθφ".contains(c)) || ".,:;-+*%()[]<>=/'\u{2212}\u{2013}\u{b0}\u{b1}\u{b2}\u{b3}_~".contains(c);
    of.len() >= 2 && text.chars().all(print) && !of.iter().all(like_markers)
}

/// Whether letters may be this tall in a plot of that height, for words that stand upright its width: a curve that swings can
/// be read as one large word.
pub fn may_be_print(tall: f64, plot: f64) -> bool {
    tall * 5.0 <= plot
}

/// The rows of print the words stand in. Where one word of a row ends and the next begins is no more than a guess, so a
/// letter is looked for in the whole of its row. `true` for words that stand upright, read along y.
fn rows(words: &[(Area, bool)]) -> Vec<(Area, bool)> {
    let mut rows: Vec<(Area, bool)> = Vec::new();
    for &(w, upright) in words {
        let turned = |a: Area| if upright { Area { x0: a.y0, y0: a.x0, x1: a.y1, y1: a.x1 } } else { a };
        let mut row = turned(w);
        while let Some(k) = rows.iter().position(|&(r, u)| {
            let r = turned(r);
            let tall = (r.y1 - r.y0).min(row.y1 - row.y0) as f64;
            let shared = r.y1.min(row.y1) as f64 - r.y0.max(row.y0) as f64;
            let gap = r.x0.max(row.x0) as f64 - r.x1.min(row.x1) as f64;
            u == upright && shared > 0.6 * tall && gap < SPACE * tall
        }) {
            let r = turned(rows.swap_remove(k).0);
            row = Area { x0: row.x0.min(r.x0), y0: row.y0.min(r.y0), x1: row.x1.max(r.x1), y1: row.y1.max(r.y1) };
        }
        rows.push((turned(row), upright));
    }
    rows
}

struct Piece {
    at: Vec<usize>,
    /// Its box, px, the far edges past it.
    b: Area,
    inside: usize,
}

/// The picture without the letters of the words. What goes on outside a row of print, as a line through a word does,
/// stays; and so does a marker, one of `markers`, that stands beside its name or half under it.
pub fn without_words(rgba: &[u8], width: usize, height: usize, paper: [f64; 3], words: &[(Area, bool)], markers: &[[f64; 2]]) -> Vec<u8> {
    let mut out = rgba.to_vec();
    let paper = paper.map(|c| c.round() as i32);
    let ink = |x: usize, y: usize| {
        let i = (y * width + x) * 4;
        (0..3).any(|k| (i32::from(rgba[i + k]) - paper[k]).abs() > INK)
    };
    let rows = rows(words);
    let wide: Vec<Area> = rows
        .iter()
        .map(|&(r, upright)| {
            let by = (OUT * if upright { r.x1 - r.x0 } else { r.y1 - r.y0 } as f64).ceil() as usize;
            Area { x0: r.x0.saturating_sub(by), y0: r.y0.saturating_sub(by), x1: (r.x1 + by).min(width), y1: (r.y1 + by).min(height) }
        })
        .collect();
    let mut print = vec![false; width * height];
    for a in &wide {
        for y in a.y0..a.y1 {
            print[y * width + a.x0.min(a.x1)..y * width + a.x1].fill(true);
        }
    }
    let mut seen = vec![false; width * height];
    for (&(row, upright), a) in rows.iter().zip(&wide) {
        let tall = if upright { row.x1 - row.x0 } else { row.y1 - row.y0 } as f64;
        // a letter that touches a line is not told from it: past this it is something else
        let most = (4.0 * tall * tall) as usize;
        let mut pieces = Vec::new();
        for start in (a.y0..a.y1).flat_map(|y| (a.x0..a.x1).map(move |x| y * width + x)) {
            if seen[start] || !ink(start % width, start / width) {
                continue;
            }
            seen[start] = true;
            let mut p = Piece { at: vec![start], b: Area { x0: width, y0: height, x1: 0, y1: 0 }, inside: 0 };
            let mut next = 0;
            while next < p.at.len() {
                let (x, y) = (p.at[next] % width, p.at[next] / width);
                next += 1;
                p.inside += usize::from(print[y * width + x]);
                p.b = Area { x0: p.b.x0.min(x), y0: p.b.y0.min(y), x1: p.b.x1.max(x + 1), y1: p.b.y1.max(y + 1) };
                for v in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                    for u in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                        let q = v * width + u;
                        if !seen[q] && ink(u, v) {
                            seen[q] = true;
                            p.at.push(q);
                        }
                    }
                }
            }
            if p.inside as f64 >= MOSTLY * p.at.len() as f64 && p.at.len() - p.inside <= most {
                pieces.push(p);
            }
        }
        // along the row and across it
        let along = |b: &Area| if upright { (b.y0 as f64, b.y1 as f64) } else { (b.x0 as f64, b.x1 as f64) };
        let across = |b: &Area| if upright { (b.x0 as f64, b.x1 as f64) } else { (b.y0 as f64, b.y1 as f64) };
        let middle = (across(&row).0 + across(&row).1) / 2.0;
        // where the letters stand: the box they were read in is a good deal taller. What is drawn under or over them is none
        let letters: Vec<(f64, f64)> = pieces.iter().map(|p| across(&p.b)).filter(|b| b.0 < middle && b.1 > middle).collect();
        let half = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied()
        };
        let band = half(letters.iter().map(|l| l.0).collect()).zip(half(letters.iter().map(|l| l.1).collect()));
        let off = |p: &Piece| {
            let (b, (top, bottom)) = (across(&p.b), band.unwrap_or(across(&row)));
            let (at, slack) = ((b.0 + b.1) / 2.0, OFF * (bottom - top));
            at < top - slack || at > bottom + slack
        };
        let marker = |p: &Piece| {
            let b = &p.b;
            if !markers.iter().any(|m| m[0] >= b.x0 as f64 && m[0] <= b.x1 as f64 && m[1] >= b.y0 as f64 && m[1] <= b.y1 as f64) {
                return false;
            }
            let (from, to) = along(b);
            let clear = |side: &dyn Fn(&Area) -> f64| pieces.iter().filter(|o| !std::ptr::eq(*o, p)).map(|o| side(&o.b)).filter(|g| *g > -0.5).fold(f64::INFINITY, f64::min);
            let (before, after) = (clear(&|o| from - along(o).1), clear(&|o| along(o).0 - to));
            // under or over the letters, or first or last with a space between
            let (top, bottom) = across(b);
            top > middle || bottom < middle || (before.is_infinite() && after > APART * tall) || (after.is_infinite() && before > APART * tall)
        };
        let (gone, kept): (Vec<&Piece>, Vec<&Piece>) = pieces.iter().partition(|p| !off(p) && !marker(p));
        // what is no letter of this row can be one of the next
        kept.iter().flat_map(|p| &p.at).for_each(|&q| seen[q] = false);
        for p in gone {
            // with the soft edge around it
            for &q in &p.at {
                let (x, y) = (q % width, q / width);
                for v in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                    for u in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                        let i = (v * width + u) * 4;
                        (0..3).for_each(|k| out[i + k] = paper[k].clamp(0, 255) as u8);
                    }
                }
            }
        }
    }
    out
}
