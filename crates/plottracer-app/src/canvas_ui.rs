//! The canvas's own state, and the menu it opens. What it draws and takes is in `overlays.rs`, how in `canvas.rs`.

use crate::overlays::{LiveDrag, Px};
use crate::workspace::Workspace;
use egui::Pos2;

/// The Select tool's four ways of selecting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectWay {
    #[default]
    Rectangle,
    Lasso,
    Series,
    Point,
}

#[derive(Default)]
pub struct CanvasUi {
    /// The image pixel under the pointer, or under the grip being dragged; None off the figure.
    pub hover: Option<Px>,
    pub drag: Option<LiveDrag>,
    pub select: SelectWay,
    /// The strip of ways to select is folded out.
    pub select_open: bool,
    /// Points selected across several lines, `(series, point)`; the active line's share is in `Workspace::selected`.
    pub lines: Vec<(i64, i64)>,
    /// The point the user picked to look at, not merely the one just placed: a spider's live spoke follows it.
    pub picked: Option<usize>,
    /// The next vertex begins another ring of this series' shape.
    pub new_ring: Option<usize>,
    /// Names offered under the category ticks, one per tick.
    pub offered_names: Option<Vec<Option<String>>>,
    /// What a connected agent is pointing at, while it is up.
    pub agent_marks: Option<crate::overlays::Mark>,
    /// "Edit value" was picked on this point: the table opens its editor there and takes the request.
    pub edit_value: Option<usize>,
    pub menu: Option<Menu>,
    /// The user moved the view or worked on the figure: a window resize no longer fits it again.
    pub(crate) adjusted: bool,
    /// A box, lasso or line is being dragged: the view holds still under it.
    pub(crate) dragging_shape: bool,
    /// Arrow keys moved something: one undo step when they are let go.
    pub(crate) nudged: bool,
}

/// A menu at the pointer. Open one with `w.canvas.menu = Some(Menu::new(at, items))`, from a right click anywhere.
pub struct Menu {
    pub at: Pos2,
    pub items: Vec<MenuItem>,
    /// It opened in this frame: the click that opened it must not close it.
    pub(crate) fresh: bool,
}

pub enum MenuItem {
    Do { label: String, enabled: bool, run: Box<dyn FnOnce(&mut Workspace)> },
    Divider,
}

impl MenuItem {
    pub fn new(label: impl Into<String>, run: impl FnOnce(&mut Workspace) + 'static) -> Self {
        MenuItem::Do { label: label.into(), enabled: true, run: Box::new(run) }
    }

    pub fn enabled(mut self, on: bool) -> Self {
        if let MenuItem::Do { enabled, .. } = &mut self {
            *enabled = on;
        }
        self
    }
}

impl Menu {
    pub fn new(at: Pos2, items: Vec<MenuItem>) -> Self {
        Menu { at, items, fresh: true }
    }
}
