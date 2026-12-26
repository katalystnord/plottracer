//! Rust port of `core/connectedPoints.ts`: measurement containers.
//!
//! An ordered list of connections, each a flat list of pixel coordinates (x1, y1, x2, y2, ...) for one drawn
//! measurement. The in-memory form of a project's saved measurements; the derived values live in
//! `model::measurement_values`. The TypeScript's three subclasses differ only in their connectivity, so here they
//! are three constructors of one type.

#[derive(Debug, Clone, PartialEq)]
pub struct ConnectedPoints {
    connections: Vec<Vec<f64>>,
    /// Points per connection: 2 distance, 3 angle, -1 when it varies (area).
    connectivity: i32,
}

impl ConnectedPoints {
    pub fn new(connectivity: i32) -> Self {
        ConnectedPoints { connections: Vec::new(), connectivity }
    }

    /// Two points per connection: [x1, y1, x2, y2].
    pub fn distance() -> Self {
        Self::new(2)
    }

    /// Three points per connection: arm point, vertex, arm point.
    pub fn angle() -> Self {
        Self::new(3)
    }

    /// A polygon per connection, any number of vertices, flattened.
    pub fn area() -> Self {
        Self::new(-1)
    }

    pub fn connectivity(&self) -> i32 {
        self.connectivity
    }

    /// Stored as given; nothing is checked.
    pub fn add_connection(&mut self, plist: Vec<f64>) {
        self.connections.push(plist);
    }

    pub fn connection_points(&self, index: i64) -> Option<&[f64]> {
        if index < 0 {
            return None;
        }
        self.connections.get(index as usize).map(|c| c.as_slice())
    }

    pub fn connection_count(&self) -> usize {
        self.connections.len()
    }

    /// Pixel length of a connection; `None` unless this is a distance container and the connection exists.
    /// Trailing extra numbers are ignored; a missing coordinate makes the length NaN, as in the TypeScript.
    pub fn get_distance(&self, index: i64) -> Option<f64> {
        if self.connectivity != 2 {
            return None;
        }
        let c = self.connection_points(index)?;
        let at = |i: usize| c.get(i).copied().unwrap_or(f64::NAN);
        let dx = at(0) - at(2);
        let dy = at(1) - at(3);
        Some((dx * dx + dy * dy).sqrt())
    }
}
