//! Files dragged over the window and dropped on it, on the data device the clipboard already has.

use std::io::{ErrorKind, Read};
use std::os::unix::io::AsRawFd;
use std::sync::Mutex;
use std::time::Duration;

use sctk::data_device_manager::data_device::DataDeviceData;
use sctk::data_device_manager::data_offer::DragOffer;
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::calloop::{LoopHandle, PostAction, RegistrationToken};
use sctk::reexports::client::Proxy;
use sctk::reexports::client::protocol::wl_data_device::WlDataDevice;
use sctk::reexports::client::protocol::wl_data_device_manager::DndAction;

use crate::state::{State, set_non_blocking};

const URI_LIST: &str = "text/uri-list";
/// A list longer than this is not read to its end.
const LONGEST: usize = 1 << 20;
/// How long the program the files come from may take to give the list.
const PATIENCE: Duration = Duration::from_secs(5);

/// What happens to files dragged over the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drag {
    /// Files are held over the window.
    Over,
    /// They left again, or were let go where they are not taken.
    Left,
    /// They were dropped: the `text/uri-list` as it came.
    Dropped(Vec<u8>),
    /// They were dropped, but the list did not come, or not whole.
    Unread,
}

type Listener = Box<dyn Fn(Drag) + Send>;
static LISTENER: Mutex<Option<Listener>> = Mutex::new(None);

/// Be told of files dragged over this program's windows. Called on the clipboard's own thread. Until this is called no
/// drag is accepted.
pub fn on_drag(listener: impl Fn(Drag) + Send + 'static) {
    *LISTENER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(listener));
}

fn tell(what: Drag) {
    if let Some(l) = &*LISTENER.lock().unwrap_or_else(|e| e.into_inner()) {
        l(what);
    }
}

fn is_heard() -> bool {
    LISTENER.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The list being read.
struct Reading {
    pipe: RegistrationToken,
    limit: Option<RegistrationToken>,
    offer: DragOffer,
}

#[derive(Default)]
pub(crate) struct DragState {
    over: bool,
    reading: Option<Reading>,
}

fn offer_of(device: &WlDataDevice) -> Option<DragOffer> {
    device.data::<DataDeviceData>()?.drag_offer()
}

impl State {
    pub(crate) fn drag_enter(&mut self, device: &WlDataDevice) {
        let Some(offer) = offer_of(device) else { return };
        let takes = is_heard() && offer.with_mime_types(|m| m.iter().any(|m| m == URI_LIST));
        if takes {
            offer.set_actions(DndAction::Copy, DndAction::Copy);
            offer.accept_mime_type(offer.serial, Some(URI_LIST.into()));
            self.drag.over = true;
            tell(Drag::Over);
        } else {
            offer.set_actions(DndAction::empty(), DndAction::empty());
            offer.accept_mime_type(offer.serial, None);
        }
    }

    pub(crate) fn drag_leave(&mut self) {
        if std::mem::take(&mut self.drag.over) {
            tell(Drag::Left);
        }
    }

    pub(crate) fn drag_dropped(&mut self, device: &WlDataDevice) {
        let Some(offer) = offer_of(device) else { return };
        if !std::mem::take(&mut self.drag.over) {
            offer.destroy();
            return;
        }
        // finishing an offer whose action was never settled is a protocol error, which ends the program
        if offer.inner().version() >= 3 && offer.selected_action != DndAction::Copy {
            offer.destroy();
            tell(Drag::Left);
            return;
        }
        // one list at a time: a second drop takes the place of one that has not come
        if let Some(r) = &self.drag.reading {
            self.loop_handle.remove(r.pipe);
            self.drag_read(false);
        }
        if !self.read_list(offer.clone()) {
            offer.destroy();
            tell(Drag::Unread);
        }
    }

    fn read_list(&mut self, offer: DragOffer) -> bool {
        let Ok(pipe) = offer.receive(URI_LIST.into()) else { return false };
        if set_non_blocking(pipe.as_raw_fd()).is_err() {
            return false;
        }
        let mut list = Vec::new();
        let read = self.loop_handle.insert_source(pipe, move |_, file, state: &mut State| {
            let file = unsafe { file.get_mut() };
            let mut part = [0; 4096];
            loop {
                match file.read(&mut part) {
                    Ok(0) => {
                        state.drag_read(true);
                        tell(Drag::Dropped(std::mem::take(&mut list)));
                        return PostAction::Remove;
                    },
                    Ok(n) if list.len() + n <= LONGEST => list.extend_from_slice(&part[..n]),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => return PostAction::Continue,
                    Err(e) if e.kind() == ErrorKind::Interrupted => {},
                    Ok(_) | Err(_) => {
                        state.drag_read(false);
                        tell(Drag::Unread);
                        return PostAction::Remove;
                    },
                }
            }
        });
        let Ok(pipe) = read else { return false };
        let limit = self.loop_handle.insert_source(Timer::from_duration(PATIENCE), |_, _, state: &mut State| {
            if let Some(r) = &mut state.drag.reading {
                r.limit = None;
                let pipe = r.pipe;
                state.loop_handle.remove(pipe);
                state.drag_read(false);
                tell(Drag::Unread);
            }
            TimeoutAction::Drop
        });
        self.drag.reading = Some(Reading { pipe, limit: limit.ok(), offer });
        true
    }

    /// The reading is over. `whole`: the list came, so the other program is told the drop is done. Otherwise the offer
    /// is only destroyed, which tells it that nothing was taken.
    fn drag_read(&mut self, whole: bool) {
        let Some(r) = self.drag.reading.take() else { return };
        let handle: &LoopHandle<'static, State> = &self.loop_handle;
        if let Some(l) = r.limit {
            handle.remove(l);
        }
        if whole {
            r.offer.finish();
        }
        r.offer.destroy();
    }
}
