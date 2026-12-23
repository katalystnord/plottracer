//! A value that counts its changes: what is drawn from it is built again only when it changed.

use std::ops::{Deref, DerefMut};

/// Reading goes through as if the wrapper were not there. Any mutable use counts as a change, so nobody has to
/// remember to say so, and forgetting [`Tracked::quiet`] costs time, never a stale picture.
pub struct Tracked<T> {
    value: T,
    revision: u64,
    generation: u64,
}

impl<T> Tracked<T> {
    pub fn new(value: T) -> Self {
        Tracked { value, revision: 0, generation: 0 }
    }

    /// Grows with every change; compare it to know whether what you built from the value still holds.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Which value this is: grows only when another is put in its place.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Mutable access that is not a change, for a method that takes `&mut self` only to read.
    pub fn quiet(&mut self) -> &mut T {
        &mut self.value
    }

    /// Count a change made through [`Tracked::quiet`].
    pub fn touch(&mut self) {
        self.revision += 1;
    }

    /// Put another value in its place. The count goes on, so an old revision never matches the new value.
    pub fn replace(&mut self, value: T) {
        self.value = value;
        self.revision += 1;
        self.generation += 1;
    }
}

impl<T> Deref for Tracked<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Tracked<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.revision += 1;
        &mut self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_counted_and_a_read_is_not() {
        let mut t = Tracked::new(vec![1]);
        assert_eq!((t.len(), t.revision()), (1, 0));
        t.push(2);
        assert_eq!(t.revision(), 1);
        t.quiet().sort();
        assert_eq!(t.revision(), 1);
        t.replace(vec![]);
        assert_eq!((t.len(), t.revision(), t.generation()), (0, 2, 1));
    }
}
