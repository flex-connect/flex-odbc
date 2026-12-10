//! The Win32 confirmation adapter.
//!
//! A Yes/No message box owned by the installer's window; the default button is
//! No, so an accidental Enter declines the operation. The setup engine asks
//! only when a window handle is present.

use flex_odbc::setup_engine::engine::{Confirmation, SetupConfirm};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_YESNO, MessageBoxW,
};

/// A Yes/No `MessageBoxW` owned by `owner`.
pub struct Win32Confirm {
    owner: isize,
}

impl Win32Confirm {
    pub fn new(owner: isize) -> Self {
        Self { owner }
    }
}

impl SetupConfirm for Win32Confirm {
    fn confirm(&mut self, what: Confirmation, dsn: &str) -> bool {
        let text = match what {
            Confirmation::Overwrite => {
                format!("A data source named {dsn} already exists. Overwrite it?")
            }
            Confirmation::Remove => format!("Remove the data source {dsn}?"),
        };
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let caption: Vec<u16> = "flex-odbc setup\0".encode_utf16().collect();
        // SAFETY: both strings are NUL-terminated and outlive the call; the
        // owner is the installer-supplied window handle as an isize.
        let result = unsafe {
            MessageBoxW(
                self.owner as HWND,
                text.as_ptr(),
                caption.as_ptr(),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            )
        };
        result == IDYES
    }
}
