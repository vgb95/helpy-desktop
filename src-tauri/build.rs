fn main() {
    #[cfg(target_os = "macos")]
    {
        let sck_src = std::path::Path::new("macos/sck_audio.m");
        if sck_src.exists() {
            println!("cargo:rerun-if-changed=macos/sck_audio.m");
            cc::Build::new()
                .file(sck_src)
                .flag("-fobjc-arc")
                .flag("-Wno-deprecated-declarations")
                .compile("helpy_sck_audio");
            println!("cargo:rustc-link-lib=framework=ScreenCaptureKit");
            println!("cargo:rustc-link-lib=framework=CoreMedia");
            println!("cargo:rustc-link-lib=framework=Foundation");
            println!("cargo:rustc-link-lib=framework=AVFoundation");
        }
    }
    tauri_build::build();
}
