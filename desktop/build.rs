fn main() {
    println!("cargo:rerun-if-changed=macos/Speech.swift");
    let output = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("relay-speech");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let target = if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64") {
            "arm64-apple-macosx11.0"
        } else {
            "x86_64-apple-macosx11.0"
        };
        let status = std::process::Command::new("xcrun")
            .args([
                "swiftc",
                "-O",
                "-target",
                target,
                "macos/Speech.swift",
                "-o",
            ])
            .arg(&output)
            .status()
            .expect("Xcode Command Line Tools are required");
        assert!(status.success(), "Could not build system speech component");
    }
    println!("cargo:rustc-env=RELAY_SPEECH_HELPER={}", output.display());
}
