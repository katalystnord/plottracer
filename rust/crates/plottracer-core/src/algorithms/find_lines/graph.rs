//! Rust port of `algorithms/findLines/graph.ts`: the centerline as a GRAPH. Nodes are free ends and junction
//! clusters, edges the pixel chains between them. A pixel's degree is its topological degree (1 end, 2 chain, 3+
//! junction) because redundant diagonal links are dropped: a diagonal step that an orthogonal pair already covers
//! is not a second path.

use std::collections::HashSet;

/// A pixel, or a sub-pixel point, as [y, x] (row first, as the image is stored).
pub type Yx = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Junc,
    End,
    Dot,
}

impl NodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeKind::Junc => "junc",
            NodeKind::End => "end",
            NodeKind::Dot => "dot",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GraphNode {
    pub pix: Vec<Yx>,
    pub kind: NodeKind,
    /// Center, as x, y.
    pub c: [f64; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct GraphEdge {
    pub a: Option<usize>,
    pub b: Option<usize>,
    pub pix: Vec<Yx>,
    /// A closed loop with no node on it.
    pub is_loop: bool,
}

const N8: [(isize, isize); 8] = [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)];

/// What is known of the set pixels only: a line covers a small share of a picture, and a list for every pixel took 24
/// bytes of each.
struct OnLine<T> {
    /// Each pixel's place among the set ones, counted from 1.
    place: std::rc::Rc<Vec<u32>>,
    of: Vec<T>,
}

impl<T> std::ops::Index<usize> for OnLine<T> {
    type Output = T;
    fn index(&self, i: usize) -> &T {
        &self.of[self.place[i] as usize - 1]
    }
}

impl<T> std::ops::IndexMut<usize> for OnLine<T> {
    fn index_mut(&mut self, i: usize) -> &mut T {
        &mut self.of[self.place[i] as usize - 1]
    }
}

/// Neighbors of every set pixel of `skel` (redundant diagonals dropped), and the set pixels in row-major order.
fn pixel_adjacency(skel: &[u8], w: usize, h: usize) -> (OnLine<Vec<usize>>, Vec<usize>) {
    let on = |y: isize, x: isize| y >= 0 && x >= 0 && y < h as isize && x < w as isize && skel[y as usize * w + x as usize] == 1;
    let keys: Vec<usize> = (0..w * h).filter(|&i| skel[i] != 0).collect();
    let mut place = vec![0u32; w * h];
    for (n, &i) in keys.iter().enumerate() {
        place[i] = n as u32 + 1;
    }
    let mut adj = OnLine { place: std::rc::Rc::new(place), of: vec![Vec::new(); keys.len()] };
    for &i in &keys {
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        for (dy, dx) in N8 {
            let (yy, xx) = (y + dy, x + dx);
            if !on(yy, xx) {
                continue;
            }
            if dy != 0 && dx != 0 && (on(y + dy, x) || on(y, x + dx)) {
                continue;
            }
            adj[i].push(yy as usize * w + xx as usize);
        }
    }
    (adj, keys)
}

pub fn skeleton_graph(skel: &[u8], w: usize, h: usize) -> (Vec<GraphNode>, Vec<GraphEdge>) {
    let (adj, keys) = pixel_adjacency(skel, w, h);
    let yx = |i: usize| -> Yx { [(i / w) as f64, (i % w) as f64] };
    let deg = |i: usize| adj[i].len();
    let mut owner: OnLine<Option<usize>> = OnLine { place: adj.place.clone(), of: vec![None; keys.len()] };
    let mut owned: Vec<usize> = Vec::new();
    let mut nodes: Vec<GraphNode> = Vec::new();
    // junction pixels that touch form one node
    for &i in &keys {
        if deg(i) < 3 || owner[i].is_some() {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![i];
        owner[i] = Some(nodes.len());
        owned.push(i);
        while let Some(p) = stack.pop() {
            comp.push(p);
            for &q in &adj[p] {
                if deg(q) >= 3 && owner[q].is_none() {
                    owner[q] = Some(nodes.len());
                    owned.push(q);
                    stack.push(q);
                }
            }
        }
        nodes.push(GraphNode { pix: comp.into_iter().map(yx).collect(), kind: NodeKind::Junc, c: [0.0, 0.0] });
    }
    for &i in &keys {
        if deg(i) <= 1 {
            owner[i] = Some(nodes.len());
            owned.push(i);
            nodes.push(GraphNode { pix: vec![yx(i)], kind: if deg(i) == 1 { NodeKind::End } else { NodeKind::Dot }, c: [0.0, 0.0] });
        }
    }
    for n in nodes.iter_mut() {
        let (mut sx, mut sy) = (0.0, 0.0);
        for p in &n.pix {
            sx += p[1];
            sy += p[0];
        }
        n.c = [sx / n.pix.len() as f64, sy / n.pix.len() as f64];
    }
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut used: HashSet<(usize, usize)> = HashSet::new();
    let key = |p: usize, q: usize| if p < q { (p, q) } else { (q, p) };
    for (nid, n) in nodes.iter().enumerate() {
        for p_yx in &n.pix {
            let p = p_yx[0] as usize * w + p_yx[1] as usize;
            for &q in &adj[p] {
                if owner[q] == Some(nid) {
                    continue;
                }
                if !used.insert(key(p, q)) {
                    continue;
                }
                let mut path = vec![p, q];
                let (mut prev, mut cur) = (p, q);
                while owner[cur].is_none() {
                    let Some(&r) = adj[cur].iter().find(|&&r| r != prev) else { break };
                    used.insert(key(cur, r));
                    path.push(r);
                    prev = cur;
                    cur = r;
                }
                edges.push(GraphEdge { a: Some(nid), b: owner[cur], pix: path.into_iter().map(yx).collect(), is_loop: false });
            }
        }
    }
    // loops with no node at all
    let mut seen: HashSet<usize> = HashSet::new();
    for e in &edges {
        for p in &e.pix {
            seen.insert(p[0] as usize * w + p[1] as usize);
        }
    }
    seen.extend(owned.iter().copied());
    let mut visited = OnLine { place: adj.place.clone(), of: vec![false; keys.len()] };
    for &s in &keys {
        if visited[s] {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![s];
        visited[s] = true;
        while let Some(p) = stack.pop() {
            comp.push(p);
            for &q in &adj[p] {
                if !visited[q] {
                    visited[q] = true;
                    stack.push(q);
                }
            }
        }
        if comp.iter().any(|p| seen.contains(p)) {
            continue;
        }
        let start = comp[0];
        let mut path = vec![start];
        let (mut prev, mut cur): (Option<usize>, usize) = (None, start);
        loop {
            let tail = &path[path.len().saturating_sub(2)..];
            let nxt: Vec<usize> = adj[cur].iter().copied().filter(|&r| Some(r) != prev && !tail.contains(&r)).collect();
            if nxt.is_empty() || (nxt[0] == start && path.len() > 2) {
                break;
            }
            prev = Some(cur);
            cur = nxt[0];
            if cur == start {
                break;
            }
            path.push(cur);
        }
        path.push(start);
        edges.push(GraphEdge { a: None, b: None, pix: path.into_iter().map(yx).collect(), is_loop: true });
    }
    (nodes, edges)
}
