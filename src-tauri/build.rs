fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=macos/sck_audio.m");
        let sck_src = std::path::Path::new("macos/sck_audio.m");
        if sck_src.exists() {
            cc::Build::new()
                .file(sck_src)
                .flag("-fobjc-arc")
                .flag("-Wno-deprecated-declarations")
                .compile("helpy_sck_audio");
            println!("cargo:rustc-link-lib=framework=ScreenCaptureKit");
            println!("cargo:rustc-link-lib=framework=CoreGraphics");
            println!("cargo:rustc-link-lib=framework=CoreMedia");
            println!("cargo:rustc-link-lib=framework=Foundation");
            println!("cargo:rustc-link-lib=framework=AVFoundation");
        }

        println!("cargo:rerun-if-changed=macos/eventkit_calendar.m");
        let ek_src = std::path::Path::new("macos/eventkit_calendar.m");
        if ek_src.exists() {
            cc::Build::new()
                .file(ek_src)
                .flag("-fobjc-arc")
                .flag("-Wno-deprecated-declarations")
                .compile("helpy_eventkit_calendar");
            println!("cargo:rustc-link-lib=framework=EventKit");
            println!("cargo:rustc-link-lib=framework=Foundation");
        }

        println!("cargo:rerun-if-changed=macos/apple_speech.m");
        let speech_src = std::path::Path::new("macos/apple_speech.m");
        if speech_src.exists() {
            cc::Build::new()
                .file(speech_src)
                .flag("-fobjc-arc")
                .flag("-Wno-deprecated-declarations")
                .compile("helpy_apple_speech");
            println!("cargo:rustc-link-lib=framework=Speech");
            println!("cargo:rustc-link-lib=framework=Foundation");
        }
    }
    tauri_build::build();
}
