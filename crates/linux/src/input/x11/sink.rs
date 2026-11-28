use super::pointer_read::PointerRead;
use super::sink_error::SinkError;
use crate::input::keyboard::keymap::Keymap;
use crate::input::keyboard::keymap_edit::KeymapEdit;
use crate::system::x11::window_at_point::GrabProbe;
use agent_desktop_core::{AdapterError, WindowOwner};

pub(crate) trait X11Sink {
    fn key(&mut self, code: u8, down: bool) -> Result<(), SinkError>;
    fn button(&mut self, code: u8, down: bool) -> Result<(), SinkError>;
    fn move_to(&mut self, x: i16, y: i16) -> Result<(), SinkError>;
    fn round_trip(&mut self) -> Result<(), SinkError>;
    fn pointer(&mut self) -> Result<PointerRead, SinkError>;
    fn keys_down(&mut self) -> Result<[u8; 32], SinkError>;
    fn keymap(&mut self) -> Result<Keymap, SinkError>;
    fn ensure_text_state(&mut self) -> Result<(), AdapterError>;
    fn edit_keymap(&mut self, edit: &KeymapEdit) -> Result<(), SinkError>;
    fn root_size(&mut self) -> Result<(u16, u16), SinkError>;
    /// Holds the X server for this connection: no other client's request
    /// runs until `release_server`.
    fn hold_server(&mut self) -> Result<(), SinkError>;
    fn release_server(&mut self) -> Result<(), SinkError>;
    /// The owner of the window at `pixel`, read on this connection.
    fn owner_at(
        &mut self,
        pixel: (i32, i32),
        probe: GrabProbe,
    ) -> Result<Option<WindowOwner>, AdapterError>;
}
