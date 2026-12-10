fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "set_app_icon",
            "set_call_active",
            "open_mic_settings",
        ]),
    ))
    .expect("failed to run tauri-build");
}
