//! Grabs a cycling app's window and runs OCR. Returns raw observations only:
//! which app it was, and what each app's screen means, live in `race_core::screen`.

pub use race_core::screen::{Observation, ScreenApp};

#[cfg(target_os = "macos")]
mod macos;

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("no screen recording permission")]
    NoPermission,
    #[error("no supported app window found")]
    WindowNotFound,
    #[error("couldn’t capture the app window")]
    CaptureFailed,
    #[error("screen capture is not supported on this OS")]
    Unsupported,
}

/// One frame: the app whose window was read, and its text boxes.
pub struct Frame {
    pub app: &'static dyn ScreenApp,
    pub obs: Vec<Observation>,
}

/// Screenshot + OCR of the largest window owned by one of `apps` (earlier apps win ties).
/// With `save` (a path without extension), also writes the screenshots as PNG, for testing the reader.
pub fn capture(apps: &[&'static dyn ScreenApp], save: Option<&str>) -> Result<Frame, CaptureError> {
    #[cfg(target_os = "macos")]
    return macos::capture(apps, save);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (apps, save);
        Err(CaptureError::Unsupported)
    }
}

/// OCR a PNG screenshot (debugging aid: `cargo run -p race-capture --example ocr_png -- shot.png 18500 [--fast]`).
#[cfg(target_os = "macos")]
pub use macos::{ocr_png, Level};
