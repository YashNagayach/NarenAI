//! Presentation preferences are independent of the debounced settings form.
//! The marker contains no call data. Its presence is the opt-in, so a partial
//! write or an old settings snapshot cannot silently turn off redaction.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use serde::Serialize;
use tauri::WebviewWindow;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Affinity {
    Off,
    ExcludedByOs,
    RedactionOnly,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub enabled: bool,
    pub affinity: Affinity,
    pub warning: Option<String>,
}

pub struct Privacy {
    marker: PathBuf,
    status: Mutex<Status>,
}

impl Privacy {
    pub fn load(dir: &Path) -> Self {
        let marker = dir.join("presentation-privacy.enabled");
        let (enabled, warning) = match marker.try_exists() {
            Ok(enabled) => (enabled, None),
            Err(_) => (true, Some("Could not read the presentation preference.".into())),
        };
        Self {
            marker,
            status: Mutex::new(Status {
                enabled,
                affinity: if enabled { Affinity::RedactionOnly } else { Affinity::Off },
                warning,
            }),
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().clone()
    }

    pub fn attach(&self, window: &WebviewWindow) {
        let mut state = self.status.lock();
        if state.enabled {
            self.apply(&mut state, window, true);
        }
    }

    fn apply(&self, state: &mut Status, window: &WebviewWindow, enabled: bool) {
        match platform::affinity(window, enabled) {
            Ok(affinity) => state.affinity = affinity,
            Err(error) => {
                state.affinity = Affinity::RedactionOnly;
                state.warning = Some(format!("Window capture preference could not be confirmed ({error})."));
            }
        }
    }

    fn persist(&self, enabled: bool) -> io::Result<()> {
        if enabled {
            if let Some(dir) = self.marker.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::File::create(&self.marker)?.sync_all()
        } else {
            match fs::remove_file(&self.marker) {
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
                result => result,
            }
        }
    }

    pub fn configure(&self, window: &WebviewWindow, enabled: bool) -> Status {
        let mut state = self.status.lock();
        state.warning = None;
        if let Err(error) = self.persist(enabled) {
            state.enabled = true;
            state.affinity = Affinity::RedactionOnly;
            state.warning = Some(format!("Preference could not be saved ({error}). Content is redacted for this run. Retry before restarting."));
            return state.clone();
        }
        state.enabled = enabled;
        self.apply(&mut state, window, enabled);
        state.clone()
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowDisplayAffinity, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };

    pub fn affinity(window: &WebviewWindow, enabled: bool) -> Result<Affinity, String> {
        let hwnd = window.hwnd().map_err(|error| error.to_string())?.0;
        let requested = if enabled { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        let mut actual = WDA_NONE;
        // SAFETY: Tauri owns this live, top-level HWND. Win32 writes one DWORD
        // to actual. Neither function retains pointers after returning.
        unsafe {
            if SetWindowDisplayAffinity(hwnd, requested) == 0
                || GetWindowDisplayAffinity(hwnd, &mut actual) == 0
            {
                return Err(io::Error::last_os_error().to_string());
            }
        }
        if requested != actual {
            return Err(format!("requested {requested:#x}, read back {actual:#x}"));
        }
        Ok(if enabled { Affinity::ExcludedByOs } else { Affinity::Off })
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::*;

    pub fn affinity(_: &WebviewWindow, enabled: bool) -> Result<Affinity, String> {
        // Apple documents NSWindowSharingNone as legacy. The capturing app
        // controls its ScreenCaptureKit filter. Use local redaction here.
        Ok(if enabled { Affinity::RedactionOnly } else { Affinity::Off })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_survives_reload_and_disable_is_idempotent() {
        let dir = std::env::temp_dir().join(format!("narenai-privacy-{}", std::process::id()));
        let privacy = Privacy::load(&dir);
        privacy.persist(false).unwrap();
        assert!(!Privacy::load(&dir).status().enabled);
        privacy.persist(true).unwrap();
        let restored = Privacy::load(&dir).status();
        assert!(restored.enabled);
        assert_eq!(restored.affinity, Affinity::RedactionOnly);
        privacy.persist(false).unwrap();
        privacy.persist(false).unwrap();
        assert!(!Privacy::load(&dir).status().enabled);
        fs::remove_dir(dir).unwrap();
    }
}
