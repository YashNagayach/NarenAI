fn main() {
    #[cfg(target_os = "macos")]
    {
        for file in ["native/private_reader.m", "native/reader_frame.m", "native/reader_frame.h"] {
            println!("cargo:rerun-if-changed={file}");
        }
        cc::Build::new()
            .files(["native/private_reader.m", "native/reader_frame.m"])
            .flag("-fobjc-arc")
            .flag("-Wno-deprecated-declarations") // AV renderer selectors shared with macOS 13
            .compile("narenai_reader");
        for framework in ["AppKit", "AVFoundation", "CoreMedia", "CoreVideo", "CoreText", "QuartzCore", "CoreGraphics"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
    tauri_build::build()
}
