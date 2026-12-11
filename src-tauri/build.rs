fn main() {
  tauri_build::try_build(
    tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
      "get_config",
      "connect_server",
      "set_cache_dir",
      "reset_server",
      "reload_app",
      "toggle_fullscreen",
      "is_fullscreen",
      "open_external",
    ])),
  )
  .expect("falha ao executar o tauri-build");
}
