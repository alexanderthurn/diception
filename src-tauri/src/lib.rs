use std::path::PathBuf;

#[cfg(not(target_os = "android"))]
use std::sync::Mutex;

use tauri::Manager;

// ─── Steam state (desktop only) ───────────────────────────────────────────────

/// Steam state kept alive for the lifetime of the app (identity, achievements, etc.).
/// Client is Send + Sync in steamworks 0.12.
#[cfg(not(target_os = "android"))]
struct SteamApp {
    client: steamworks::Client,
    user_name: String,
    steam_id: u64,
    app_id: u32,
    /// Keeps Steam callback registrations alive for the app lifetime
    /// (Remote Play, Game Overlay, etc.).
    #[allow(dead_code)]
    _steam_cbs: Vec<steamworks::CallbackHandle>,
    /// Steam Input, once the page started it (steam_input_init)
    input: Option<SteamInputSetup>,
}

/// The game's Steam Input actions: names as in steam_input/action_manifest.txt, handles found
/// lazily (Steam knows them only once it has loaded the manifest — 0 until then).
#[cfg(not(target_os = "android"))]
struct SteamInputSetup {
    set_name: String,
    set: u64,
    digital: Vec<(String, u64)>,
    analog: Vec<(String, u64)>,
}

/// steam_input/action_manifest.txt at the depot root — beside the exe (Windows), beside the .app
/// (macOS: exe in DICEPTION.app/Contents/MacOS) — or, in a debug build, in the project.
#[cfg(not(target_os = "android"))]
fn steam_input_manifest_path() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let mut candidates = vec![
        dir.join("steam_input").join("action_manifest.txt"),
        dir.join("..").join("..").join("..").join("steam_input").join("action_manifest.txt"),
    ];
    if cfg!(debug_assertions) {
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("steam_input").join("action_manifest.txt"));
    }
    candidates
        .into_iter()
        .find(|p| p.exists())
        .and_then(|p| p.canonicalize().ok())
        .map(|p| p.to_string_lossy().into_owned())
}

#[cfg(not(target_os = "android"))]
fn steam_input_type_name(t: steamworks::InputType) -> &'static str {
    use steamworks::InputType::*;
    match t {
        SteamController => "SteamController",
        SteamDeckController => "SteamDeckController",
        XBox360Controller => "XBox360Controller",
        XBoxOneController => "XBoxOneController",
        PS3Controller => "PS3Controller",
        PS4Controller => "PS4Controller",
        PS5Controller => "PS5Controller",
        SwitchProController => "SwitchProController",
        SwitchJoyConPair => "SwitchJoyConPair",
        SwitchJoyConSingle => "SwitchJoyConSingle",
        GenericGamepad => "GenericGamepad",
        _ => "Unknown",
    }
}

/// Starts Steam Input with the game's actions (the shipped manifest handed to Steam first).
#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_input_init(
    state: tauri::State<SteamState>,
    set_name: String,
    digital: Vec<String>,
    analog: Vec<String>,
) -> Result<bool, String> {
    let mut guard = state.lock().map_err(|e| e.to_string())?;
    let app = guard.as_mut().ok_or_else(|| "Steam not initialized".to_string())?;
    if app.input.is_some() {
        return Ok(true);
    }
    let input = app.client.input();
    let manifest = steam_input_manifest_path();
    // the path before Init and after: Steam reads it at Init, and some versions only after
    if let Some(p) = &manifest {
        input.set_input_action_manifest_file_path(p);
    }
    let ok = input.init(true);
    if let Some(p) = &manifest {
        let taken = input.set_input_action_manifest_file_path(p);
        eprintln!("[Steam] input: manifest {} ({})", p, if taken { "taken" } else { "not taken" });
    } else {
        eprintln!("[Steam] input: no shipped manifest (Steamworks' configuration only)");
    }
    input.run_frame();
    app.input = Some(SteamInputSetup {
        set_name,
        set: 0,
        digital: digital.into_iter().map(|n| (n, 0)).collect(),
        analog: analog.into_iter().map(|n| (n, 0)).collect(),
    });
    Ok(ok)
}

/// Every controller Steam Input handles: its type, each digital action pressed or not, each
/// analog action's x/y. One call a frame from the page.
#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_input_poll(state: tauri::State<SteamState>) -> Result<serde_json::Value, String> {
    let mut guard = state.lock().map_err(|e| e.to_string())?;
    let app = guard.as_mut().ok_or_else(|| "Steam not initialized".to_string())?;
    let input = app.client.input();
    let Some(setup) = app.input.as_mut() else {
        return Ok(serde_json::json!({ "controllers": [] }));
    };
    input.run_frame();
    if setup.set == 0 {
        setup.set = input.get_action_set_handle(&setup.set_name);
    }
    for (name, handle) in setup.digital.iter_mut() {
        if *handle == 0 {
            *handle = input.get_digital_action_handle(name);
        }
    }
    for (name, handle) in setup.analog.iter_mut() {
        if *handle == 0 {
            *handle = input.get_analog_action_handle(name);
        }
    }
    // STEAM_INPUT_MAX_COUNT
    let mut handles = vec![0_u64; 16];
    let count = input.get_connected_controllers_slice(&mut handles);
    handles.truncate(count);
    let mut controllers = Vec::with_capacity(count);
    for handle in handles {
        if setup.set != 0 {
            input.activate_action_set_handle(handle, setup.set);
        }
        let mut digital = serde_json::Map::new();
        for (name, action) in &setup.digital {
            // (packed structs: fields copied out, never borrowed)
            let pressed = *action != 0 && {
                let d = input.get_digital_action_data(handle, *action);
                let state = d.bState;
                state
            };
            digital.insert(name.clone(), serde_json::Value::Bool(pressed));
        }
        let mut analog = serde_json::Map::new();
        for (name, action) in &setup.analog {
            if *action == 0 {
                continue;
            }
            let a = input.get_analog_action_data(handle, *action);
            let (active, x, y) = (a.bActive, a.x, a.y);
            if active {
                analog.insert(name.clone(), serde_json::json!({ "x": x, "y": y }));
            }
        }
        controllers.push(serde_json::json!({
            "handle": handle.to_string(),
            "type": steam_input_type_name(input.get_input_type_for_handle(handle)),
            "digital": digital,
            "analog": analog,
        }));
    }
    let resolved = setup.digital.iter().chain(setup.analog.iter()).filter(|(_, h)| *h != 0).count();
    Ok(serde_json::json!({
        "set": setup.set.to_string(),
        "actions": resolved,
        "controllers": controllers,
    }))
}

#[cfg(not(target_os = "android"))]
type SteamState = Mutex<Option<SteamApp>>;

// ─── Steam commands (desktop only) ────────────────────────────────────────────

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_get_user_name(state: tauri::State<SteamState>) -> Result<String, String> {
    let guard = state.lock().map_err(|e| e.to_string())?;
    guard.as_ref()
        .map(|s| s.user_name.clone())
        .ok_or_else(|| "Steam not initialized".to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_get_steam_id(state: tauri::State<SteamState>) -> Result<u64, String> {
    let guard = state.lock().map_err(|e| e.to_string())?;
    guard.as_ref()
        .map(|s| s.steam_id)
        .ok_or_else(|| "Steam not initialized".to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_get_app_id(state: tauri::State<SteamState>) -> Result<u32, String> {
    let guard = state.lock().map_err(|e| e.to_string())?;
    guard.as_ref()
        .map(|s| s.app_id)
        .ok_or_else(|| "Steam not initialized".to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_get_game_language(state: tauri::State<SteamState>) -> Result<String, String> {
    // The language the player picked for this game in Steam, which is a separate
    // setting from the OS locale the webview sees as navigator.language.
    // Steam passes -language on launch, so that is preferred; current_game_language()
    // has no way to say "unknown" and falls back to the Steam UI language instead.
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "-language") {
        if let Some(v) = args.get(i + 1) {
            let v = v.trim().to_lowercase();
            if !v.is_empty() {
                return Ok(v);
            }
        }
    }
    let guard = state.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .map(|s| s.client.apps().current_game_language().trim().to_lowercase())
        .filter(|l| !l.is_empty())
        .ok_or_else(|| "Steam not initialized".to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_is_dev() -> bool {
    cfg!(debug_assertions)
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_quit(app_handle: tauri::AppHandle) {
    app_handle.exit(0);
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_activate_overlay(state: tauri::State<SteamState>, dialog: String) -> Result<(), String> {
    let guard = state.lock().map_err(|e| e.to_string())?;
    guard.as_ref()
        .map(|s| { s.client.friends().activate_game_overlay(&dialog); })
        .ok_or_else(|| "Steam not initialized".to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_activate_overlay_to_store(state: tauri::State<SteamState>) -> Result<(), String> {
    let guard = state.lock().map_err(|e| e.to_string())?;
    guard.as_ref()
        .map(|s| {
            s.client.friends().activate_game_overlay_to_store(
                steamworks::AppId(4429000),
                steamworks::OverlayToStoreFlag::None,
            );
        })
        .ok_or_else(|| "Steam not initialized".to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_unlock_achievement(state: tauri::State<SteamState>, achievement_id: String) -> Result<(), String> {
    let guard = state.lock().map_err(|e| e.to_string())?;
    guard.as_ref()
        .map(|s| {
            s.client.user_stats().achievement(&achievement_id).set().ok();
            s.client.user_stats().store_stats().ok();
        })
        .ok_or_else(|| "Steam not initialized".to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn open_devtools(window: tauri::WebviewWindow) {
    window.open_devtools();
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_get_stat_i32(state: tauri::State<SteamState>, stat_name: String) -> Result<i32, String> {
    let guard = state.lock().map_err(|e| e.to_string())?;
    guard.as_ref()
        .map(|s| s.client.user_stats().get_stat_i32(&stat_name).unwrap_or(0))
        .ok_or_else(|| "Steam not initialized".to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_get_unlocked_achievements(state: tauri::State<SteamState>, ids: Vec<String>) -> Result<Vec<String>, String> {
    let guard = state.lock().map_err(|e| e.to_string())?;
    guard.as_ref()
        .map(|s| {
            ids.into_iter()
                .filter(|id| s.client.user_stats().achievement(id).get().unwrap_or(false))
                .collect()
        })
        .ok_or_else(|| "Steam not initialized".to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_set_stat(state: tauri::State<SteamState>, stat_name: String, value: i32) -> Result<(), String> {
    let guard = state.lock().map_err(|e| e.to_string())?;
    guard.as_ref()
        .map(|s| {
            s.client.user_stats().set_stat_i32(&stat_name, value).ok();
            s.client.user_stats().store_stats().ok();
        })
        .ok_or_else(|| "Steam not initialized".to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_clear_achievement(state: tauri::State<SteamState>, achievement_id: String) -> Result<(), String> {
    let guard = state.lock().map_err(|e| e.to_string())?;
    guard.as_ref()
        .map(|s| {
            s.client.user_stats().achievement(&achievement_id).clear().ok();
            s.client.user_stats().store_stats().ok();
        })
        .ok_or_else(|| "Steam not initialized".to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn steam_reset_all_stats(state: tauri::State<SteamState>, achievements_too: bool) -> Result<(), String> {
    let guard = state.lock().map_err(|e| e.to_string())?;
    let app = guard.as_ref().ok_or_else(|| "Steam not initialized".to_string())?;
    app.client
        .user_stats()
        .reset_all_stats(achievements_too)
        .map_err(|_| "Steam ResetAllStats failed".to_string())?;
    app.client
        .user_stats()
        .store_stats()
        .map_err(|_| "Steam store_stats failed after reset".to_string())?;
    Ok(())
}

// ─── Storage helpers (all platforms) ─────────────────────────────────────────

const SAVE_FILENAME: &str = "diception_save.sav";

fn get_save_path(app_handle: &tauri::AppHandle) -> Result<PathBuf, String> {
    let data_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("app_data_dir error: {e}"))?;
    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("mkdir error: {e}"))?;
    Ok(data_dir.join(SAVE_FILENAME))
}

/// Read all saved key-value pairs as a JSON object string.
/// Returns `"{}"` if the save file does not yet exist.
#[tauri::command]
fn storage_read_all(app_handle: tauri::AppHandle) -> Result<String, String> {
    let path = get_save_path(&app_handle)?;
    if !path.exists() {
        return Ok("{}".to_string());
    }
    std::fs::read_to_string(&path).map_err(|e| format!("read error: {e}"))
}

/// Persist all key-value pairs (JSON object string) to the save file.
#[tauri::command]
fn storage_write_all(app_handle: tauri::AppHandle, data: String) -> Result<(), String> {
    let path = get_save_path(&app_handle)?;
    std::fs::write(&path, data).map_err(|e| format!("write error: {e}"))
}

/// Return the absolute path of the save file (for diagnostics).
#[tauri::command]
fn storage_get_path(app_handle: tauri::AppHandle) -> Result<String, String> {
    let path = get_save_path(&app_handle)?;
    Ok(path.to_string_lossy().to_string())
}

// ─── Android commands ─────────────────────────────────────────────────────────

#[tauri::command]
fn android_quit(app_handle: tauri::AppHandle) {
    app_handle.exit(0);
}

#[tauri::command]
fn android_is_dev() -> bool {
    cfg!(debug_assertions)
}

// ─── JS init scripts ──────────────────────────────────────────────────────────

#[cfg(not(target_os = "android"))]
const STEAM_INIT_SCRIPT: &str = r#"
(function() {
    var ipc = window.__TAURI_INTERNALS__;
    if (!ipc) return;
    window.steam = {
        getUserName:      function()         { return ipc.invoke('steam_get_user_name'); },
        getSteamId:       function()         { return ipc.invoke('steam_get_steam_id'); },
        getAppId:         function()         { return ipc.invoke('steam_get_app_id'); },
        isDev:            function()         { return ipc.invoke('steam_is_dev'); },
        getGameLanguage:  function()         { return ipc.invoke('steam_get_game_language'); },
        quit:             function()         { return ipc.invoke('steam_quit'); },
        activateOverlay:  function(dialog)   { return ipc.invoke('steam_activate_overlay', { dialog: dialog || 'Friends' }); },
        openStore:        function()         { return ipc.invoke('steam_activate_overlay_to_store'); },
        unlockAchievement:       function(id)    { return ipc.invoke('steam_unlock_achievement', { achievementId: id }); },
        getUnlockedAchievements: function(ids)    { return ipc.invoke('steam_get_unlocked_achievements', { ids: ids }); },
        getStatI32:              function(name)   { return ipc.invoke('steam_get_stat_i32', { statName: name }); },
        setStat:                 function(name, val){ return ipc.invoke('steam_set_stat', { statName: name, value: val }); },
        clearAchievement:        function(id)        { return ipc.invoke('steam_clear_achievement', { achievementId: id }); },
        resetAllStats:           function(achievementsToo) { return ipc.invoke('steam_reset_all_stats', { achievementsToo: !!achievementsToo }); },
        inputInit:               function(setName, digital, analog) { return ipc.invoke('steam_input_init', { setName: setName, digital: digital, analog: analog }); },
        inputPoll:               function()          { return ipc.invoke('steam_input_poll'); },
    };
    // Shift+Tab: prevent browser focus cycling and open overlay manually.
    // On macOS, Steam cannot inject into WKWebView's Metal surface, so we
    // must trigger it ourselves rather than relying on Steam's global hook.
    // F12: blocked so Steam can use it for screenshots. F8 opens devtools instead.
    window.addEventListener('keydown', function(e) {
        if (e.shiftKey && e.key === 'Tab') {
            e.preventDefault();
            window.steam.activateOverlay('Friends');
        }
        if (e.key === 'F12') {
            e.preventDefault();
            e.stopImmediatePropagation();
        }
        if (e.key === 'F8' && localStorage.getItem('dicy_gfx_fps') === 'on') {
            ipc.invoke('open_devtools').catch(function() {});
        }
    }, true);
})();
"#;

const COMMON_INIT_SCRIPT: &str = r#"
(function() {
    var ipc = window.__TAURI_INTERNALS__;
    if (!ipc) return;
    window.openUrl = function(url) { return ipc.invoke('plugin:opener|open_url', { url: url }); };
})();
"#;

const ANDROID_INIT_SCRIPT: &str = r#"
(function() {
    var ipc = window.__TAURI_INTERNALS__;
    if (!ipc) return;
    window.android = {
        quit:          function() { return ipc.invoke('android_quit'); },
        isDev:         function() { return ipc.invoke('android_is_dev'); },
    };
})();
"#;

// ─── Entry point ──────────────────────────────────────────────────────────────

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();

    // ── Desktop (Steam) setup ─────────────────────────────────────────────────
    #[cfg(not(target_os = "android"))]
    {
        let steam_result = steamworks::Client::init();

        let (steam_app, steam_available) = match steam_result {
            Ok(client) => {
                let user_name = client.friends().name();
                let steam_id  = client.user().steam_id().raw();
                let app_id    = client.utils().app_id().0;
                eprintln!("[Steam] Initialized OK: {} (ID: {}), AppId: {}", user_name, steam_id, app_id);

                // Pump Steam callbacks on a background thread so the overlay
                // can communicate, render, and respond to Shift+Tab.
                let cb_client = client.clone();
                std::thread::spawn(move || {
                    loop {
                        cb_client.run_callbacks();
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                });

                let app = SteamApp {
                    client,
                    user_name,
                    steam_id,
                    app_id,
                    _steam_cbs: Vec::new(),
                    input: None,
                };
                (Some(app), true)
            }
            Err(e) => {
                eprintln!("[Steam] Init FAILED: {:?}", e);
                (None, false)
            }
        };

        let steam_state: SteamState = Mutex::new(steam_app);

        builder = builder
            .manage(steam_state)
            .invoke_handler(tauri::generate_handler![
                steam_get_user_name,
                steam_get_steam_id,
                steam_get_app_id,
                steam_is_dev,
                steam_get_game_language,
                steam_quit,
                steam_activate_overlay,
                steam_activate_overlay_to_store,
                open_devtools,
                steam_unlock_achievement,
                steam_get_unlocked_achievements,
                steam_get_stat_i32,
                steam_set_stat,
                steam_clear_achievement,
                steam_reset_all_stats,
                steam_input_init,
                steam_input_poll,
                storage_read_all,
                storage_write_all,
                storage_get_path,
                android_quit,
                android_is_dev,
            ]);

        if steam_available {
            builder = builder.plugin(
                tauri::plugin::Builder::<tauri::Wry, ()>::new("steam-bridge")
                    .js_init_script(STEAM_INIT_SCRIPT.to_string())
                    .build(),
            );
        }

        // Common init: always inject window.openUrl
        builder = builder.plugin(
            tauri::plugin::Builder::<tauri::Wry, ()>::new("common-bridge")
                .js_init_script(COMMON_INIT_SCRIPT.to_string())
                .build(),
        );
    }

    // ── Android setup ─────────────────────────────────────────────────────────
    #[cfg(target_os = "android")]
    {
        builder = builder
            .invoke_handler(tauri::generate_handler![
                storage_read_all,
                storage_write_all,
                storage_get_path,
                android_quit,
                android_is_dev,
            ])
            .plugin(
                tauri::plugin::Builder::<tauri::Wry, ()>::new("android-bridge")
                    .js_init_script(ANDROID_INIT_SCRIPT.to_string())
                    .build(),
            )
            .plugin(
                tauri::plugin::Builder::<tauri::Wry, ()>::new("common-bridge")
                    .js_init_script(COMMON_INIT_SCRIPT.to_string())
                    .build(),
            )
            .plugin(
                tauri::plugin::Builder::<tauri::Wry, ()>::new("store")
                    .setup(|_app, api| {
                        api.register_android_plugin("com.feuerware.diception", "StorePlugin")?;
                        Ok(())
                    })
                    .build(),
            );
    }

    // ── Common setup ──────────────────────────────────────────────────────────
    builder = builder.plugin(tauri_plugin_opener::init());

    builder
        .setup(|app| {
            #[cfg(not(target_os = "android"))]
            {
                use tauri::{Emitter, Manager};
                let handle = app.handle().clone();
                if let Ok(mut guard) = app.state::<SteamState>().lock() {
                    if let Some(sa) = guard.as_mut() {
                        let client = sa.client.clone();
                        let cb_connected = sa.client.register_callback({
                            let handle = handle.clone();
                            let client = client.clone();
                            move |c: steamworks::RemotePlayConnected| {
                                let label = client
                                    .remote_play()
                                    .session(c.session)
                                    .client_name()
                                    .unwrap_or_else(|| format!("Session {}", c.session.raw()));
                                let _ = handle.emit(
                                    "steam-remote-play",
                                    serde_json::json!({
                                        "kind": "connected",
                                        "sessionId": c.session.raw(),
                                        "clientName": label,
                                    }),
                                );
                            }
                        });
                        let cb_disconnected = sa.client.register_callback({
                            let handle = handle.clone();
                            let client = client.clone();
                            move |c: steamworks::RemotePlayDisconnected| {
                                let opt_name = client
                                    .remote_play()
                                    .session(c.session)
                                    .client_name();
                                let _ = handle.emit(
                                    "steam-remote-play",
                                    serde_json::json!({
                                        "kind": "disconnected",
                                        "sessionId": c.session.raw(),
                                        "clientName": opt_name,
                                    }),
                                );
                            }
                        });
                        let cb_overlay = sa.client.register_callback({
                            let handle = handle.clone();
                            move |c: steamworks::GameOverlayActivated| {
                                let _ = handle.emit(
                                    "steam-overlay",
                                    serde_json::json!({ "active": c.active }),
                                );
                            }
                        });
                        sa._steam_cbs.push(cb_connected);
                        sa._steam_cbs.push(cb_disconnected);
                        sa._steam_cbs.push(cb_overlay);
                    }
                }
            }
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
