fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=../../native/macos/voice.m");
        cc::Build::new()
            .file("../../native/macos/voice.m")
            .flag("-fobjc-arc")
            .compile("ov_voice");
        for framework in ["AVFoundation", "AVFAudio", "CoreAudio", "Foundation"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
}
