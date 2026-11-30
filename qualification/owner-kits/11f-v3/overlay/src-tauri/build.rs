fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&["dashboard_snapshot", "task_list", "task_submit", "supervisor_status", "supervisor_stop", "integration_history"]))).expect("Preview build configuration failed");
}
