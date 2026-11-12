fn main() {
    // Declare app commands so they can be granted to the remote site
    // (https://uncs.info) through capabilities/default.json.
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&["show_notification"]),
        ),
    )
    .expect("failed to run tauri-build");
}
