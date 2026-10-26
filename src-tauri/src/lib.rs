//! NAVIG Harness — a multi-instance desktop manager for DeepSeek Harness.
//!
//! Trust boundary in one line: the manager window (`main`) is the only window with a Tauri
//! capability, so every embedded DSH webview is unprivileged and cannot call into this process.

mod commands;
mod endpoint;
mod model;
mod packs;
mod probe;
mod profiles;
mod store;
mod supervisor;

use commands::AppRuntime;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

/// Epoch milliseconds, used throughout the persisted model.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn app_data_dir(app: &tauri::AppHandle) -> PathBuf {
    if let Ok(dir) = app.path().app_data_dir() {
        return dir;
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("NAVIG Harness")
}

fn reveal_manager(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn settings_snapshot(app: &tauri::AppHandle) -> model::Settings {
    app.state::<AppRuntime>()
        .state
        .lock()
        .map(|state| state.settings.clone())
        .unwrap_or_default()
}

fn setup_tray(app: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::TrayIconBuilder;

    let show = MenuItem::with_id(app, "show", "Show NAVIG Harness", true, None::<&str>)?;
    let default_window = MenuItem::with_id(
        app,
        "default-window",
        "New window (default)",
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Quit NAVIG Harness", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &default_window, &quit])?;

    let mut builder = TrayIconBuilder::with_id("navig-harness")
        .tooltip("NAVIG Harness")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => reveal_manager(app),
            "default-window" => open_default(app),
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn register_hotkey(app: &tauri::AppHandle, combo: Option<String>) {
    let Some(combo) = combo else { return };
    match combo.parse::<tauri_plugin_global_shortcut::Shortcut>() {
        Ok(shortcut) => {
            if let Err(error) = app.global_shortcut().register(shortcut) {
                eprintln!("navig-harness: could not register the global hotkey {combo}: {error}");
            }
        }
        Err(error) => {
            eprintln!("navig-harness: ignoring invalid hotkey {combo}: {error}");
        }
    }
}

/// Open the default (or first) connection, starting it when it is a managed profile.
fn open_default(app: &tauri::AppHandle) {
    let rt = app.state::<AppRuntime>();
    let (connection, settings) = {
        let state = match rt.state.lock() {
            Ok(state) => state,
            Err(_) => return,
        };
        let chosen = state
            .settings
            .default_connection_id
            .as_deref()
            .and_then(|id| state.connections.iter().find(|c| c.id == id))
            .or_else(|| state.connections.first());
        match chosen {
            Some(connection) => (connection.clone(), state.settings.clone()),
            None => return,
        }
    };
    if let Err(error) = commands::start_connection(rt.inner(), &connection, &settings) {
        eprintln!(
            "navig-harness: could not start {}: {}",
            connection.name, error.message
        );
        return;
    }
    if let Err(error) = commands::open_window_for(
        app,
        rt.inner(),
        &connection,
        None,
        commands::OpenWindowMode::RespectPreference,
    ) {
        eprintln!("navig-harness: could not open a window: {}", error.message);
    }
}

fn default_window_size(record: &model::WindowRecord) -> (f64, f64) {
    (
        f64::from(record.width.unwrap_or(1180)).max(760.0),
        f64::from(record.height.unwrap_or(820)).max(520.0),
    )
}

fn restore_windows(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        // Give the main window and the IPC event loop a moment to be ready.
        std::thread::sleep(Duration::from_millis(900));
        let rt = app.state::<AppRuntime>();
        let (records, settings) = {
            let state = match rt.state.lock() {
                Ok(state) => state,
                Err(_) => return,
            };
            (state.windows.clone(), state.settings.clone())
        };
        if !settings.restore_windows || records.is_empty() {
            return;
        }
        for record in records {
            let connection = {
                let state = match rt.state.lock() {
                    Ok(state) => state,
                    Err(_) => return,
                };
                state.find(&record.connection_id).cloned()
            };
            let Some(connection) = connection else {
                // The connection is gone; drop its stale window record.
                forget_window(&app, &record.label);
                continue;
            };
            let ready = if connection.kind == model::ConnectionKind::LocalManaged {
                if rt.supervisor.is_running(&connection.id) {
                    true
                } else if connection.auto_connect {
                    match (connection.profile.clone(), profiles::locate()) {
                        (Some(profile), Ok(install)) => rt
                            .supervisor
                            .launch(
                                &connection.id,
                                &profile,
                                &install,
                                connection.preferred_port,
                                settings.launch_timeout_ms,
                            )
                            .is_ok(),
                        _ => false,
                    }
                } else {
                    false
                }
            } else {
                true
            };
            if !ready {
                // Nothing can serve this window right now (no managed instance running and no
                // auto-connect), so the record would only inflate the window count.
                forget_window(&app, &record.label);
                continue;
            }
            let (width, height) = default_window_size(&record);
            let mut preset = record.clone();
            preset.width = Some(width as u32);
            preset.height = Some(height as u32);
            if let Err(error) = commands::open_window_for(
                &app,
                rt.inner(),
                &connection,
                Some(&preset),
                commands::OpenWindowMode::RespectPreference,
            ) {
                eprintln!(
                    "navig-harness: could not restore the window for {}: {}",
                    connection.name, error.message
                );
            } else if connection.kind.owns_process() {
                // Restore started this instance itself, so record it as live; otherwise the manager
                // would show the "stopped" badge that reconcile wrote a moment earlier.
                if let Err(error) = commands::mark_live(rt.inner(), &connection.id) {
                    eprintln!(
                        "navig-harness: could not record the restored state for {}: {}",
                        connection.name, error.message
                    );
                }
            }
        }
        // Restore is finished, so any record still without a live window is genuinely unrestorable.
        if let Err(error) = commands::prune_windows(&app, rt.inner()) {
            eprintln!(
                "navig-harness: could not prune window records: {}",
                error.message
            );
        }
        // The manager painted before this thread ran; tell it to re-read what just changed.
        if let Err(error) = app.emit("state-changed", ()) {
            eprintln!("navig-harness: could not notify the manager about the restore: {error}");
        }
    });
}

/// `navig-harness --open "<name|id>"` starts one connection and opens its window.
///
/// The argument is matched against the connection registry only — never treated as a command.
fn handle_cli(app: tauri::AppHandle) {
    handle_cli_args(app, std::env::args().skip(1).collect());
}

/// The same routing used for a second launch: a single instance owns the registry, so the newcomer
/// hands its `--open` request to the running app and exits.
fn handle_cli_args(app: tauri::AppHandle, args: Vec<String>) {
    let requested = match args.iter().position(|arg| arg == "--open") {
        Some(index) => args.get(index + 1).cloned(),
        None => args
            .iter()
            .find_map(|arg| arg.strip_prefix("--open=").map(str::to_string)),
    };
    let Some(requested) = requested else { return };
    reveal_manager(&app);
    let rt = app.state::<AppRuntime>();
    let connection = {
        let state = match rt.state.lock() {
            Ok(state) => state,
            Err(_) => return,
        };
        state
            .connections
            .iter()
            .find(|connection| {
                connection.id == requested || connection.name.eq_ignore_ascii_case(&requested)
            })
            .cloned()
    };
    match connection {
        Some(connection) => {
            let settings = settings_snapshot(&app);
            if let Err(error) = commands::start_connection(rt.inner(), &connection, &settings) {
                eprintln!("navig-harness: --open failed: {}", error.message);
                return;
            }
            if let Err(error) = commands::open_window_for(
                &app,
                rt.inner(),
                &connection,
                None,
                commands::OpenWindowMode::RespectPreference,
            ) {
                eprintln!("navig-harness: --open failed: {}", error.message);
            }
        }
        None => eprintln!("navig-harness: no connection named `{requested}`"),
    }
}

fn persist_geometry(app: &tauri::AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let position = window.outer_position().ok();
    let size = window.inner_size().ok();
    let rt = app.state::<AppRuntime>();
    let mut state = match rt.state.lock() {
        Ok(state) => state,
        Err(_) => return,
    };
    if let Some(record) = state
        .windows
        .iter_mut()
        .find(|record| record.label == label)
    {
        if let Some(position) = position {
            record.x = Some((f64::from(position.x) / scale).round() as i32);
            record.y = Some((f64::from(position.y) / scale).round() as i32);
        }
        if let Some(size) = size {
            record.width = Some((f64::from(size.width) / scale).round() as u32);
            record.height = Some((f64::from(size.height) / scale).round() as u32);
        }
    }
    let snapshot = state.clone();
    drop(state);
    let _ = rt.store.save(&snapshot);
}

fn forget_window(app: &tauri::AppHandle, label: &str) {
    let rt = app.state::<AppRuntime>();
    let mut state = match rt.state.lock() {
        Ok(state) => state,
        Err(_) => return,
    };
    state.windows.retain(|record| record.label != label);
    let snapshot = state.clone();
    drop(state);
    let _ = rt.store.save(&snapshot);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // A second launch must not run a second registry: surface the existing window and hand
            // the request to the instance that already owns the state and the processes.
            reveal_manager(app);
            handle_cli_args(app.clone(), argv.into_iter().skip(1).collect());
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        reveal_manager(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle().clone();
            let dir = app_data_dir(&handle);
            let _ = std::fs::create_dir_all(&dir);
            app.manage(AppRuntime::new(dir));
            if let Err(error) = setup_tray(&handle) {
                // A missing tray icon must not stop the app from running.
                eprintln!("navig-harness: tray unavailable: {error}");
            }
            register_hotkey(&handle, settings_snapshot(&handle).global_hotkey);
            restore_windows(handle.clone());
            handle_cli(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            let label = window.label().to_string();
            let app = window.app_handle().clone();
            if label == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let settings = settings_snapshot(&app);
                    if settings.run_in_tray {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
                return;
            }
            if !label.starts_with("dsh-") {
                return;
            }
            match event {
                WindowEvent::CloseRequested { .. } => persist_geometry(&app, &label),
                WindowEvent::Destroyed => forget_window(&app, &label),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::get_state,
            commands::list_profiles,
            commands::create_profile,
            commands::reveal_profile,
            commands::save_connection,
            commands::duplicate_connection,
            commands::delete_connection,
            commands::set_default,
            commands::toggle_favorite,
            commands::test_connection,
            commands::discover_instances,
            commands::connect,
            commands::disconnect,
            commands::stop_managed,
            commands::open_window,
            commands::close_window,
            commands::focus_window,
            commands::reload_window,
            commands::list_windows,
            commands::connection_logs,
            commands::update_settings,
            commands::open_data_dir,
            commands::app_info,
            commands::pack_overview,
            commands::install_pack_entry,
            commands::remove_pack_entry,
            commands::apply_pack,
            commands::export_pack,
            commands::hide_manager,
            commands::reload_manager,
        ]);

    let app = builder
        .build(tauri::generate_context!())
        .expect("NAVIG Harness failed to start");

    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            // Only processes this app spawned are ever stopped, and only when the setting allows it.
            let stop_owned = handle
                .state::<AppRuntime>()
                .state
                .lock()
                .map(|state| state.settings.stop_owned_on_exit)
                .unwrap_or(false);
            if stop_owned {
                let stopped = handle.state::<AppRuntime>().supervisor.stop_all();
                if !stopped.is_empty() {
                    eprintln!("navig-harness: stopped {} owned instance(s)", stopped.len());
                }
            }
        }
    });
}
