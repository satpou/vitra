fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/macos_shot.m");
        println!("cargo:rustc-link-lib=framework=AppKit");
        println!("cargo:rustc-link-lib=framework=WebKit");
        cc::Build::new()
            .file("src/macos_shot.m")
            .flag("-fobjc-arc")
            .compile("macos_shot");
    }
    tauri_build::build();
}
