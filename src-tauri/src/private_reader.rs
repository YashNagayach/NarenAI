//! Native reader IPC. Only completed text enters the optional media surface.
use tauri::{ipc::Channel, WebviewWindow};

#[tauri::command]
pub async fn open_private_reader(
    window: WebviewWindow,
    privacy: tauri::State<'_, crate::privacy::Privacy>,
    closed: Channel<bool>,
) -> Result<(), String> {
    let status = privacy.status();
    if window.label() != "main" || !status.enabled || status.warning.is_some() {
        return Err("Enable Presentation Privacy before opening the reader.".into());
    }
    #[cfg(target_os = "macos")]
    {
        mac::open(window, closed).await
    }
    #[cfg(not(target_os = "macos"))]
    {
        drop(closed);
        Err("The protected reader requires macOS.".into())
    }
}

#[tauri::command]
pub async fn update_private_reader(window: WebviewWindow, text: String) -> Result<(), String> {
    if window.label() != "main" || text.len() > 64 * 1024 {
        return Err("Invalid reader update.".into());
    }
    #[cfg(target_os = "macos")]
    return window
        .with_webview(move |view| unsafe {
            // AppKit main thread. Native code copies the UTF-8 slice during this call.
            mac::nr_reader_update(view.inner().cast(), text.as_ptr(), text.len());
        })
        .map_err(|error| error.to_string());
    #[cfg(not(target_os = "macos"))]
    Err("The protected reader requires macOS.".into())
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::ffi::c_void;

    extern "C" {
        fn nr_reader_open(
            view: *mut c_void,
            context: *mut c_void,
            closed: extern "C" fn(*mut c_void, bool),
        ) -> bool;
        pub(super) fn nr_reader_update(view: *mut c_void, text: *const u8, len: usize);
    }

    extern "C" fn finished(context: *mut c_void, failed: bool) {
        // Ownership transfers to AppKit only on a successful open. It calls back once.
        let channel = unsafe { Box::from_raw(context.cast::<Channel<bool>>()) };
        let _ = channel.send(failed);
    }

    pub(super) async fn open(window: WebviewWindow, closed: Channel<bool>) -> Result<(), String> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        window
            .with_webview(move |view| {
                let context = Box::into_raw(Box::new(closed));
                let opened = unsafe { nr_reader_open(view.inner().cast(), context.cast(), finished) };
                if !opened {
                    unsafe { drop(Box::from_raw(context)) };
                }
                let _ = tx.send(opened);
            })
            .map_err(|error| error.to_string())?;
        match rx.await {
            Ok(true) => Ok(()),
            _ => Err("Could not open the protected reader. Content remains redacted.".into()),
        }
    }
}
