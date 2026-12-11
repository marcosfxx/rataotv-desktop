use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
  AppHandle, Manager, State, Theme, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_opener::OpenerExt;

const MAIN_WINDOW: &str = "main";
const SETUP_PAGE: &str = "index.html";
const DEFAULT_SERVER: &str = "http://100.102.171.2:5173";
const APP_QUERY_KEY: &str = "app";
const APP_QUERY_VALUE: &str = "desktop";
const MAX_RECENT: usize = 6;
const MAX_URL_LENGTH: usize = 2048;
const TRAY_ICON: &[u8] = include_bytes!("../icons/32x32.png");

/// Script injected into every top-level page of the webview.
///
/// It provides the shell shortcuts (F11 / Ctrl+R / Esc) and routes external
/// links to the system browser while keeping same-origin links inside the app.
const APP_SHELL_SCRIPT: &str = include_str!("../injected.js");

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StoredConfig {
  server_url: Option<String>,
  recent: Vec<String>,
  cache_dir: Option<String>,
  updated_at: Option<u64>,
}

struct AppState {
  config: Mutex<StoredConfig>,
  config_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConfigView {
  server_url: Option<String>,
  recent: Vec<String>,
  cache_dir: Option<String>,
  default_cache_dir: String,
  app_version: String,
  platform: String,
  fullscreen: bool,
}

fn now_secs() -> u64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|duration| duration.as_secs())
    .unwrap_or_default()
}

/// Accepts only absolute http(s) URLs without credentials and strips the
/// query/fragment so the server origin stays stable across sessions.
fn normalize_server_url(raw: &str) -> Result<Url, String> {
  let trimmed = raw.trim();
  if trimmed.is_empty() {
    return Err("Informe a URL do servidor do RatãoTV.".to_string());
  }
  if trimmed.len() > MAX_URL_LENGTH {
    return Err("A URL é longa demais.".to_string());
  }

  let mut url = Url::parse(trimmed).map_err(|_| {
    "URL inválida. Use o formato http://host:porta ou https://host.".to_string()
  })?;

  if !matches!(url.scheme(), "http" | "https") {
    return Err("A URL precisa começar com http:// ou https://.".to_string());
  }
  if url.host_str().unwrap_or_default().is_empty() {
    return Err("A URL precisa incluir um host.".to_string());
  }
  if !url.username().is_empty() || url.password().is_some() {
    return Err("A URL não pode conter usuário ou senha.".to_string());
  }

  url.set_fragment(None);
  url.set_query(None);

  let path = url.path().trim_end_matches('/').to_string();
  url.set_path(&path);

  Ok(url)
}

/// Base path used by the configured server (always ending in `/`).
fn base_path(url: &Url) -> String {
  let path = url.path().trim_end_matches('/');
  if path.is_empty() {
    "/".to_string()
  } else {
    format!("{path}/")
  }
}

/// Checks scheme, host, port and (when configured) the base path prefix.
fn is_allowed_site(config: &StoredConfig, target: &Url) -> bool {
  if !matches!(target.scheme(), "http" | "https") {
    return false;
  }

  let server = config
    .server_url
    .as_deref()
    .and_then(|value| Url::parse(value).ok());

  let Some(server) = server else {
    return false;
  };

  if server.scheme() != target.scheme()
    || server.host_str() != target.host_str()
    || server.port_or_known_default() != target.port_or_known_default()
  {
    return false;
  }

  let base = base_path(&server);
  if base == "/" {
    return true;
  }

  target.path() == base.trim_end_matches('/') || target.path().starts_with(&base)
}

/// Local setup assets served by Tauri. In debug builds the built-in static
/// server uses localhost, so loopback URLs are also treated as local there.
fn is_local_app_url(url: &Url) -> bool {
  match url.scheme() {
    "tauri" | "about" | "data" | "blob" | "ipc" => true,
    "http" | "https" => {
      matches!(url.host_str(), Some("tauri.localhost") | Some("ipc.localhost"))
        || (cfg!(debug_assertions)
          && matches!(url.host_str(), Some("localhost") | Some("127.0.0.1")))
    }
    _ => false,
  }
}

fn open_external_url(app: &AppHandle, target: &Url) {
  if !matches!(target.scheme(), "http" | "https") {
    return;
  }
  if !target.username().is_empty() || target.password().is_some() {
    return;
  }
  let _ = app
    .opener()
    .open_url(target.to_string(), None::<&str>);
}

fn navigation_allowed(app: &AppHandle, target: &Url) -> bool {
  if is_local_app_url(target) {
    return true;
  }

  if matches!(target.scheme(), "http" | "https") {
    let allowed = {
      let state = app.state::<AppState>();
      let result = match state.config.lock() {
        Ok(config) => is_allowed_site(&config, target),
        Err(_) => false,
      };
      result
    };

    if allowed {
      return true;
    }

    // External http(s): hand off to the operating system browser.
    open_external_url(app, target);
  }

  false
}

fn site_url(server: &str) -> Result<Url, String> {
  let mut url = Url::parse(server).map_err(|_| "Servidor inválido.".to_string())?;
  url.set_fragment(None);
  url.set_query(None);
  url
    .query_pairs_mut()
    .append_pair(APP_QUERY_KEY, APP_QUERY_VALUE);
  Ok(url)
}

fn navigate_to_server(app: &AppHandle, server: &str) -> Result<(), String> {
  let url = site_url(server)?;
  let window = app
    .get_webview_window(MAIN_WINDOW)
    .ok_or_else(|| "Janela principal indisponível.".to_string())?;

  window
    .navigate(url)
    .map_err(|error| format!("Não foi possível abrir o servidor: {error}"))
}

fn resolve_config_path(app: &AppHandle) -> io::Result<PathBuf> {
  let directory = app
    .path()
    .app_config_dir()
    .map_err(|error| io::Error::new(io::ErrorKind::Other, error.to_string()))?;

  fs::create_dir_all(&directory)?;
  Ok(directory.join("config.json"))
}

fn load_config(path: &Path) -> StoredConfig {
  let Ok(raw) = fs::read_to_string(path) else {
    return StoredConfig::default();
  };

  let mut config: StoredConfig = serde_json::from_str(&raw).unwrap_or_default();

  config.server_url = config
    .server_url
    .take()
    .and_then(|value| normalize_server_url(&value).ok())
    .map(|url| url.to_string());

  config.recent = std::mem::take(&mut config.recent)
    .into_iter()
    .filter_map(|value| normalize_server_url(&value).ok())
    .map(|url| url.to_string())
    .collect();
  config.recent.truncate(MAX_RECENT);

  config
}

/// Atomic-ish write: write a sibling temp file and rename it over the original.
fn save_config(path: &Path, config: &StoredConfig) -> Result<(), String> {
  let serialized = serde_json::to_vec_pretty(config)
    .map_err(|error| format!("Falha ao serializar a configuração: {error}"))?;

  if let Some(parent) = path.parent() {
    fs::create_dir_all(parent)
      .map_err(|error| format!("Falha ao criar a pasta de configuração: {error}"))?;
  }

  let temporary = path.with_extension("json.tmp");
  fs::write(&temporary, serialized)
    .map_err(|error| format!("Falha ao gravar a configuração: {error}"))?;

  #[cfg(target_os = "windows")]
  {
    if path.exists() {
      fs::remove_file(path)
        .map_err(|error| format!("Falha ao substituir a configuração: {error}"))?;
    }
  }

  fs::rename(&temporary, path)
    .map_err(|error| format!("Falha ao salvar a configuração: {error}"))
}

fn default_cache_dir(app: &AppHandle) -> PathBuf {
  app
    .path()
    .app_cache_dir()
    .map(|directory| directory.join("webview"))
    .unwrap_or_else(|_| PathBuf::from("cache"))
}

fn config_view(app: &AppHandle, config: &StoredConfig) -> ConfigView {
  let fullscreen = app
    .get_webview_window(MAIN_WINDOW)
    .and_then(|window| window.is_fullscreen().ok())
    .unwrap_or(false);

  ConfigView {
    server_url: config.server_url.clone(),
    recent: config.recent.clone(),
    cache_dir: config.cache_dir.clone(),
    default_cache_dir: default_cache_dir(app).to_string_lossy().to_string(),
    app_version: app.package_info().version.to_string(),
    platform: std::env::consts::OS.to_string(),
    fullscreen,
  }
}

/// Configuration commands are only valid while the shell setup page is loaded.
/// This prevents the remote site from repointing the app to another server.
fn ensure_setup_origin(app: &AppHandle) -> Result<(), String> {
  let window = app
    .get_webview_window(MAIN_WINDOW)
    .ok_or_else(|| "Janela principal indisponível.".to_string())?;

  let current = window
    .url()
    .map_err(|error| format!("Não foi possível identificar a página atual: {error}"))?;

  if is_local_app_url(&current) {
    Ok(())
  } else {
    Err("Esta ação está disponível apenas na tela de configuração do app.".to_string())
  }
}

fn notify_fullscreen(window: &WebviewWindow, fullscreen: bool) {
  let script = format!(
    "window.dispatchEvent(new CustomEvent('rataotv:fullscreen', {{ detail: {} }}));",
    fullscreen
  );
  let _ = window.eval(script);
}

fn set_and_report_fullscreen(window: &WebviewWindow, fullscreen: bool) -> Result<(), String> {
  window
    .set_fullscreen(fullscreen)
    .map_err(|error| format!("Não foi possível alterar a tela cheia: {error}"))?;
  notify_fullscreen(window, fullscreen);
  Ok(())
}

fn open_setup_window(app: &AppHandle) -> tauri::Result<()> {
  if let Some(window) = app.get_webview_window("setup") {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    return Ok(());
  }
  WebviewWindowBuilder::new(app, "setup", WebviewUrl::App(SETUP_PAGE.into()))
    .title("RatãoTV — Configurações")
    .inner_size(820.0, 880.0)
    .min_inner_size(620.0, 560.0)
    .center()
    .theme(Some(Theme::Dark))
    .devtools(cfg!(debug_assertions))
    .build()?;
  Ok(())
}

fn show_main_window(app: &AppHandle) {
  if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
  }
}

fn handle_tray_menu(app: &AppHandle, id: &str) {
  match id {
    "tray-open" => show_main_window(app),
    "tray-reload" => {
      if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.reload();
      }
    }
    "tray-settings" => {
      if let Err(error) = open_setup_window(app) {
        eprintln!("Não foi possível abrir as configurações: {error}");
      }
    }
    "tray-fullscreen" => {
      if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        if let Ok(current) = window.is_fullscreen() {
          let _ = set_and_report_fullscreen(&window, !current);
        }
      }
    }
    "tray-quit" => app.exit(0),
    _ => {}
  }
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
  let open = MenuItem::with_id(app, "tray-open", "Abrir", true, None::<&str>)?;
  let reload = MenuItem::with_id(app, "tray-reload", "Recarregar", true, None::<&str>)?;
  let fullscreen = MenuItem::with_id(app, "tray-fullscreen", "Tela cheia", true, None::<&str>)?;
  let settings = MenuItem::with_id(app, "tray-settings", "Servidor e cache…", true, None::<&str>)?;
  let quit = MenuItem::with_id(app, "tray-quit", "Sair", true, None::<&str>)?;
  let separator = PredefinedMenuItem::separator(app)?;

  let menu = Menu::with_items(
    app,
    &[&open, &reload, &fullscreen, &settings, &separator, &quit],
  )?;

  let icon = tauri::image::Image::from_bytes(TRAY_ICON)?;
  TrayIconBuilder::new()
    .icon(icon)
    .tooltip("RatãoTV")
    .menu(&menu)
    .show_menu_on_left_click(false)
    .on_menu_event(|app, event| handle_tray_menu(app, event.id.as_ref()))
    .on_tray_icon_event(|tray, event| {
      if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
      } = event
      {
        show_main_window(tray.app_handle());
      }
    })
    .build(app)?;
  Ok(())
}

#[tauri::command]
fn get_config(app: AppHandle, state: State<'_, AppState>) -> Result<ConfigView, String> {
  ensure_setup_origin(&app)?;

  let snapshot = {
    let config = state
      .config
      .lock()
      .map_err(|_| "Configuração indisponível.".to_string())?;
    config.clone()
  };

  Ok(config_view(&app, &snapshot))
}

#[tauri::command]
fn connect_server(
  app: AppHandle,
  state: State<'_, AppState>,
  url: String,
) -> Result<ConfigView, String> {
  ensure_setup_origin(&app)?;

  let normalized = normalize_server_url(&url)?;
  let server = normalized.to_string();

  let snapshot = {
    let mut config = state
      .config
      .lock()
      .map_err(|_| "Configuração indisponível.".to_string())?;

    config.server_url = Some(server.clone());
    config.recent.retain(|recent| recent != &server);
    config.recent.insert(0, server.clone());
    config.recent.truncate(MAX_RECENT);
    config.updated_at = Some(now_secs());

    save_config(&state.config_path, &config)?;
    config.clone()
  };

  let view = config_view(&app, &snapshot);
  navigate_to_server(&app, &server)?;
  if let Some(setup) = app.get_webview_window("setup") {
    let _ = setup.close();
  }
  Ok(view)
}

#[tauri::command]
fn set_cache_dir(
  app: AppHandle,
  state: State<'_, AppState>,
  path: String,
) -> Result<ConfigView, String> {
  let trimmed = path.trim();
  let cache_dir = if trimmed.is_empty() {
    None
  } else {
    let candidate = PathBuf::from(trimmed);
    if !candidate.is_absolute() {
      return Err("Use um caminho absoluto, por exemplo D:\\RatãoTV\\cache.".to_string());
    }
    fs::create_dir_all(&candidate)
      .map_err(|error| format!("Não foi possível criar a pasta de cache: {error}"))?;
    Some(candidate.to_string_lossy().to_string())
  };

  let snapshot = {
    let mut config = state
      .config
      .lock()
      .map_err(|_| "Configuração indisponível.".to_string())?;
    config.cache_dir = cache_dir;
    config.updated_at = Some(now_secs());
    save_config(&state.config_path, &config)?;
    config.clone()
  };

  Ok(config_view(&app, &snapshot))
}

#[tauri::command]
fn reset_server(app: AppHandle, state: State<'_, AppState>) -> Result<ConfigView, String> {
  ensure_setup_origin(&app)?;

  let snapshot = {
    let mut config = state
      .config
      .lock()
      .map_err(|_| "Configuração indisponível.".to_string())?;

    config.server_url = None;
    config.updated_at = Some(now_secs());

    save_config(&state.config_path, &config)?;
    config.clone()
  };

  Ok(config_view(&app, &snapshot))
}

#[tauri::command]
fn reload_app(app: AppHandle) -> Result<(), String> {
  let window = app
    .get_webview_window(MAIN_WINDOW)
    .ok_or_else(|| "Janela principal indisponível.".to_string())?;

  window
    .reload()
    .map_err(|error| format!("Não foi possível recarregar: {error}"))
}

#[tauri::command]
fn toggle_fullscreen(app: AppHandle) -> Result<bool, String> {
  let window = app
    .get_webview_window(MAIN_WINDOW)
    .ok_or_else(|| "Janela principal indisponível.".to_string())?;

  let next = !window
    .is_fullscreen()
    .map_err(|error| format!("Não foi possível consultar a tela cheia: {error}"))?;

  set_and_report_fullscreen(&window, next)?;
  Ok(next)
}

#[tauri::command]
fn is_fullscreen(app: AppHandle) -> Result<bool, String> {
  let window = app
    .get_webview_window(MAIN_WINDOW)
    .ok_or_else(|| "Janela principal indisponível.".to_string())?;

  window
    .is_fullscreen()
    .map_err(|error| format!("Não foi possível consultar a tela cheia: {error}"))
}

/// Opens a link in the operating system browser. Same-origin links are
/// navigated inside the app so cookies/sessions are preserved.
#[tauri::command]
fn open_external(app: AppHandle, url: String) -> Result<(), String> {
  let target = Url::parse(url.trim()).map_err(|_| "Link inválido.".to_string())?;

  if !matches!(target.scheme(), "http" | "https") {
    return Err("Somente links http(s) podem ser abertos.".to_string());
  }
  if !target.username().is_empty() || target.password().is_some() {
    return Err("Links com credenciais não são permitidos.".to_string());
  }

  let same_site = {
    let state = app.state::<AppState>();
    let result = match state.config.lock() {
      Ok(config) => is_allowed_site(&config, &target),
      Err(_) => false,
    };
    result
  };

  if same_site {
    let window = app
      .get_webview_window(MAIN_WINDOW)
      .ok_or_else(|| "Janela principal indisponível.".to_string())?;

    window
      .navigate(target)
      .map_err(|error| format!("Não foi possível abrir o link no app: {error}"))
  } else {
    app
      .opener()
      .open_url(target.to_string(), None::<&str>)
      .map_err(|error| format!("Não foi possível abrir o navegador: {error}"))
  }
}

pub fn run() {
  tauri::Builder::default()
    // The single-instance plugin must be registered first (Windows guidance).
    .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
      show_main_window(app);
    }))
    .plugin(tauri_plugin_window_state::Builder::default().build())
    .plugin(tauri_plugin_opener::init())
    .plugin(tauri_plugin_updater::Builder::new().build())
    .setup(|app| {
      let handle = app.handle().clone();
      let config_path = resolve_config_path(&handle)?;
      let mut config = load_config(&config_path);
      if config.server_url.is_none() {
        config.server_url = Some(DEFAULT_SERVER.to_string());
        config.updated_at = Some(now_secs());
        let _ = save_config(&config_path, &config);
      }
      let cache_dir = config
        .cache_dir
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| default_cache_dir(&handle));
      let _ = fs::create_dir_all(&cache_dir);
      #[cfg(target_os = "windows")]
      std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &cache_dir);
      let initial_server = config
        .server_url
        .clone()
        .unwrap_or_else(|| DEFAULT_SERVER.to_string());
      let initial_url = site_url(&initial_server)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error))?;

      app.manage(AppState {
        config: Mutex::new(config),
        config_path,
      });

      let navigation_app = handle.clone();
      let new_window_app = handle.clone();

      let window = WebviewWindowBuilder::new(
        app,
        MAIN_WINDOW,
        WebviewUrl::External(initial_url),
      )
      .title("RatãoTV")
      .inner_size(1280.0, 800.0)
      .min_inner_size(1024.0, 640.0)
      .center()
      .theme(Some(Theme::Dark))
      // Release builds have no devtools and no context menu shortcut.
      .devtools(cfg!(debug_assertions))
      .initialization_script(APP_SHELL_SCRIPT)
      .on_navigation(move |url| navigation_allowed(&navigation_app, url))
      .on_new_window(move |url, _features| {
        if matches!(url.scheme(), "http" | "https") {
          open_external_url(&new_window_app, &url);
        }
        tauri::webview::NewWindowResponse::Deny
      })
      .build()?;

      let _ = window.set_focus();
      setup_tray(&handle)?;

      Ok(())
    })
    .invoke_handler(tauri::generate_handler![
      get_config,
      connect_server,
      set_cache_dir,
      reset_server,
      reload_app,
      toggle_fullscreen,
      is_fullscreen,
      open_external
    ])
    .run(tauri::generate_context!())
    .expect("falha ao iniciar o RatãoTV");
}
