//! On-demand screenshot for "ask about my screen". Only taken when the user
//! presses the button or hotkey; nothing is captured in the background.

use base64::Engine as _;
use image::{imageops::FilterType, DynamicImage, RgbaImage};

/// Long edge cap: keeps uploads small and matches what vision models use.
const MAX_EDGE: u32 = 1568;

/// Capture the primary display as base64 JPEG.
pub fn capture_jpeg_b64() -> Result<String, String> {
    let img = capture_primary()?;
    encode_jpeg_b64(img)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn capture_primary() -> Result<RgbaImage, String> {
    let monitors = xcap::Monitor::all().map_err(|e| permission_hint(&e.to_string()))?;
    let monitor = monitors
        .iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .or_else(|| monitors.first())
        .ok_or("No display found.")?;
    monitor
        .capture_image()
        .map_err(|e| permission_hint(&e.to_string()))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn capture_primary() -> Result<RgbaImage, String> {
    Err("Screen capture is available on macOS and Windows.".into())
}

#[allow(dead_code)]
fn permission_hint(raw: &str) -> String {
    if cfg!(target_os = "macos") {
        format!(
            "NarenAI couldn't capture your screen. Allow it under System Settings → Privacy & Security → Screen & System Audio Recording. ({raw})"
        )
    } else {
        format!("NarenAI couldn't capture your screen: {raw}")
    }
}

pub fn encode_jpeg_b64(img: RgbaImage) -> Result<String, String> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Err("The screenshot was empty.".into());
    }
    let mut dynimg = DynamicImage::ImageRgba8(img);
    let long = w.max(h);
    if long > MAX_EDGE {
        let scale = MAX_EDGE as f32 / long as f32;
        let (nw, nh) = (
            ((w as f32 * scale).round() as u32).max(1),
            ((h as f32 * scale).round() as u32).max(1),
        );
        dynimg = dynimg.resize_exact(nw, nh, FilterType::Triangle);
    }
    let rgb = dynimg.to_rgb8();
    let mut bytes = Vec::with_capacity(256 * 1024);
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80);
    enc.encode_image(&rgb).map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downscales_and_encodes_jpeg() {
        let img = RgbaImage::from_pixel(3200, 1800, image::Rgba([30, 60, 90, 255]));
        let b64 = encode_jpeg_b64(img).unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
        assert_eq!(&bytes[..2], &[0xFF, 0xD8], "JPEG magic");
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!(decoded.width(), MAX_EDGE);
        assert_eq!(decoded.height(), 882);
    }

    #[test]
    fn rejects_empty() {
        assert!(encode_jpeg_b64(RgbaImage::new(0, 0)).is_err());
    }
}
