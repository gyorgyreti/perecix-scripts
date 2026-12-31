fn main() {
    let mut windows = tauri_build::WindowsAttributes::new();
    // The scripts may do anything on the computer that the user can, so the app runs as administrator. (Not the one for tests.)
    if std::env::var_os("CARGO_FEATURE_DRIVE").is_none() {
        windows = windows.app_manifest(include_str!("admin.manifest"));
    }
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("the build of Perecix Scripts failed");
}
