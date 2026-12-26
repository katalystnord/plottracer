//! Rust port of `engine/history.ts`: a generic undo/redo stack.
//!
//! Snapshot-based, not command-based: the whole session state is cheap to capture and the project format already
//! round-trips it losslessly, so a snapshot stack is far less code and bug surface than an inverse for every
//! mutator. Classic past/present/future: a commit pushes the old present and clears the redo branch.

#[derive(Debug, Clone)]
pub struct History<T> {
    past: Vec<T>,
    present: T,
    future: Vec<T>,
    max_depth: usize,
}

/// Retained undo steps by default: deep enough never to feel lossy, bounded for a very long session.
pub const DEFAULT_MAX_DEPTH: usize = 100;

impl<T: Clone> History<T> {
    pub fn new(initial: T) -> Self {
        Self::with_max_depth(initial, DEFAULT_MAX_DEPTH)
    }

    pub fn with_max_depth(initial: T, max_depth: usize) -> Self {
        History { past: Vec::new(), present: initial, future: Vec::new(), max_depth }
    }

    /// Record a new committed state: the previous present becomes undoable (the oldest dropped past the cap) and
    /// the redo branch is discarded.
    pub fn commit(&mut self, next: T) {
        let prev = std::mem::replace(&mut self.present, next);
        self.past.push(prev);
        if self.past.len() > self.max_depth {
            self.past.remove(0);
        }
        self.future.clear();
    }

    /// The present state said anew: another view of it, which is no step of its own.
    pub fn amend(&mut self, present: T) {
        self.present = present;
    }

    /// Step back one state, returning the snapshot to restore, or None with nothing to undo.
    pub fn undo(&mut self) -> Option<T> {
        let prev = self.past.pop()?;
        let cur = std::mem::replace(&mut self.present, prev);
        self.future.push(cur);
        Some(self.present.clone())
    }

    /// Step forward one undone state, or None with nothing to redo.
    pub fn redo(&mut self) -> Option<T> {
        let next = self.future.pop()?;
        let cur = std::mem::replace(&mut self.present, next);
        self.past.push(cur);
        Some(self.present.clone())
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Forget the oldest steps while what is kept takes more than `most`, but never the last `least`. `size` is a
    /// state's own, given the one after it: what they share is counted once.
    pub fn keep_within(&mut self, most: usize, least: usize, size: impl Fn(&T, &T) -> usize) {
        let mut total = 0usize;
        let mut kept = 0;
        for i in (0..self.past.len()).rev() {
            total = total.saturating_add(size(&self.past[i], self.past.get(i + 1).unwrap_or(&self.present)));
            if kept >= least && total > most {
                self.past.drain(..=i);
                break;
            }
            kept += 1;
        }
    }

    /// The current committed state, without moving the stacks.
    pub fn present(&self) -> &T {
        &self.present
    }

    /// Discard all history and restart from `initial` (the whole document replaced).
    pub fn reset(&mut self, initial: T) {
        self.past.clear();
        self.present = initial;
        self.future.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_steps_are_forgotten_oldest_first_but_never_the_last_few() {
        let mut h = History::new(0usize);
        for i in 1..=30 {
            h.commit(i);
            h.keep_within(100, 3, |_, _| 10);
        }
        assert_eq!(h.past, (20..30).collect::<Vec<_>>());
        h.keep_within(0, 3, |_, _| 10);
        assert_eq!(h.past, [27, 28, 29]);
        h.keep_within(100, 3, |_, _| 10);
        assert_eq!((h.past.len(), *h.present()), (3, 30));
    }
}
