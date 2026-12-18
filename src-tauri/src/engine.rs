//! `aetherplay --engine`: the launch engine without any window, driven by the
//! native v1 interface (aetherplay-ui) over a local socket.
//!
//! One JSON object per line. Interface -> engine:
//! `{"cmd":"launch","romId":1,"fullscreen":false}`, `{"cmd":"cancel","romId":1}`,
//! `{"cmd":"support","slugs":["n64"]}`.
//! Engine -> interface: `{"event":"launch-state",...}` (same states as the web
//! interface gets), `{"event":"launch-result","ok":true,...}`,
//! `{"event":"support","map":{...}}`.
//! Settings: `{"cmd":"call","id":7,"name":"get_settings","args":{...}}` runs
//! the same command as the web settings page and answers
//! `{"event":"reply","id":7,"ok":true,"result":...}`. Progress events
//! (`install-progress`, `netplay`, `server-status`, `aep-update`,
//! `aep-update-progress`) are forwarded as is.

use serde_json::{Value, json};
use tauri::{AppHandle, Listener, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::broadcast;

pub const PORT: u16 = 47831;

pub fn wanted() -> bool {
    std::env::args().any(|a| a == "--engine")
}

pub fn start(app: AppHandle) {
    let (tx, _) = broadcast::channel::<String>(256);
    {
        let tx = tx.clone();
        app.listen_any("launch-state", move |e| {
            let mut v: Value = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
            v["event"] = json!("launch-state");
            let _ = tx.send(v.to_string());
        });
    }
    for name in ["ingame-menu", "install-progress", "netplay", "server-status", "aep-update", "aep-update-progress", "rom-download"] {
        let tx = tx.clone();
        app.listen_any(name, move |e| {
            let data: Value = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
            let _ = tx.send(json!({ "event": name, "data": data }).to_string());
        });
    }
    tauri::async_runtime::spawn(async move {
        // Usual port, else any free one (Windows can reserve ports without
        // any program listening); the port goes to `engine.port` for the UI.
        let listener = match tokio::net::TcpListener::bind(("127.0.0.1", PORT)).await {
            Ok(l) => l,
            Err(_) => match tokio::net::TcpListener::bind(("127.0.0.1", 0)).await {
                Ok(l) => l,
                Err(e) => {
                    crate::shell::log(&app, &format!("moteur : aucun port disponible ({e})"));
                    app.exit(1);
                    return;
                }
            },
        };
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(PORT);
        if let Ok(dir) = app.path().app_local_data_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("engine.port"), port.to_string());
        }
        crate::shell::log(&app, &format!("moteur : à l'écoute sur 127.0.0.1:{port}"));
        loop {
            let Ok((sock, _)) = listener.accept().await else { continue };
            let app = app.clone();
            let tx = tx.clone();
            tauri::async_runtime::spawn(async move {
                serve(app.clone(), sock, tx).await;
                // The interface is gone: quit once no game is starting or
                // running (an update being installed quits by itself).
                while crate::LAUNCHING.load(std::sync::atomic::Ordering::SeqCst) || crate::updater::applying() {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
                app.exit(0);
            });
        }
    });
}

async fn serve(app: AppHandle, sock: tokio::net::TcpStream, tx: broadcast::Sender<String>) {
    let (rd, mut wr) = sock.into_split();
    let mut events = tx.subscribe();
    let writer = tauri::async_runtime::spawn(async move {
        while let Ok(line) = events.recv().await {
            if wr.write_all(format!("{line}\n").as_bytes()).await.is_err() {
                break;
            }
        }
    });
    let mut lines = BufReader::new(rd).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let rom_id = msg["romId"].as_u64().unwrap_or(0);
        match msg["cmd"].as_str() {
            Some("launch") => {
                let (app, tx) = (app.clone(), tx.clone());
                let fullscreen = msg["fullscreen"].as_bool().unwrap_or(false);
                tauri::async_runtime::spawn(async move {
                    let answer = match crate::launch(app, rom_id, fullscreen).await {
                        Ok(r) => json!({ "event": "launch-result", "ok": true, "result": r }),
                        Err(e) => json!({ "event": "launch-result", "ok": false, "romId": rom_id, "error": e }),
                    };
                    let _ = tx.send(answer.to_string());
                });
            }
            // Remote play: a launch too (same states and result).
            Some("netplay_host") | Some("netplay_join") => {
                let (app, tx) = (app.clone(), tx.clone());
                let host = msg["cmd"] == "netplay_host";
                tauri::async_runtime::spawn(async move {
                    let r = if host {
                        let to: Vec<String> = serde_json::from_value(msg["to"].clone()).unwrap_or_default();
                        crate::netplay_host(app, rom_id, to).await
                    } else {
                        match serde_json::from_value(msg["session"].clone()) {
                            Ok(session) => crate::netplay_join(app, rom_id, session).await,
                            Err(e) => {
                                let _ = tx.send(json!({ "event": "launch-result", "ok": false, "romId": rom_id, "error": { "message": e.to_string() } }).to_string());
                                return;
                            }
                        }
                    };
                    let answer = match r {
                        Ok(r) => json!({ "event": "launch-result", "ok": true, "result": r }),
                        Err(e) => json!({ "event": "launch-result", "ok": false, "romId": rom_id, "error": e }),
                    };
                    let _ = tx.send(answer.to_string());
                });
            }
            Some("cancel") => crate::native_cancel(app.clone(), rom_id),
            Some("support") => {
                let queries: Vec<Value> = msg["slugs"]
                    .as_array()
                    .map(|a| a.iter().map(|s| json!({ "platformSlug": s })).collect())
                    .unwrap_or_default();
                let map = crate::native_platform_support(app.clone(), queries);
                let _ = tx.send(json!({ "event": "support", "map": map }).to_string());
            }
            Some("call") => {
                let (app, tx) = (app.clone(), tx.clone());
                tauri::async_runtime::spawn(async move {
                    let name = msg["name"].as_str().unwrap_or_default().to_string();
                    let answer = match call(app, &name, &msg["args"]).await {
                        Ok(r) => json!({ "event": "reply", "id": msg["id"], "ok": true, "result": r }),
                        Err(e) => json!({ "event": "reply", "id": msg["id"], "ok": false, "error": e }),
                    };
                    let _ = tx.send(answer.to_string());
                });
            }
            _ => {}
        }
    }
    writer.abort();
}

fn val<T: serde::Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

/// The settings commands of the web page, for the native interface.
async fn call(app: AppHandle, name: &str, a: &Value) -> Result<Value, String> {
    let s = |k: &str| a[k].as_str().unwrap_or_default().to_string();
    let opt = |k: &str| a[k].as_str().map(str::to_owned);
    match name {
        "get_settings" => val(crate::get_settings(app)),
        "login" => crate::login(&app, s("server_url"), s("username"), s("password")).await,
        "logout" => crate::logout(&app).and_then(val),
        "display_info" => val(crate::display_info(app)),
        "set_ui_scale" => crate::set_ui_scale(app, a["scale"].as_f64().unwrap_or(0.0)).and_then(val),
        "set_window_size" => {
            let size: Option<[u32; 2]> = serde_json::from_value(a["size"].clone()).ok().flatten();
            crate::set_window_size(app, size).and_then(val)
        }
        "set_lite_effects" => crate::set_lite_effects(app, a["lite"].as_bool()).and_then(val),
        "set_option" => crate::set_option(app, s("name"), a["value"].as_bool().unwrap_or(false)).and_then(val),
        "catalog" => val(crate::catalog()),
        "installable" => val(crate::installable()),
        "install_emulator" => crate::install_emulator(app, s("id")).await.and_then(val),
        "set_emulator_path" => crate::set_emulator_path(app, s("id"), opt("path")).and_then(val),
        "set_platform_emulator" => crate::set_platform_emulator(app, s("platform"), opt("id")).and_then(val),
        "set_save_dir" => crate::set_save_dir(app, s("id"), opt("path")).and_then(val),
        "save_dirs" => crate::save_dirs(app).and_then(val),
        "cache_list" => crate::cache_list(app).and_then(val),
        "cache_delete" => crate::cache_delete(app, s("path")).and_then(val),
        "cache_clear" => crate::cache_clear(app).and_then(val),
        "import_save" => crate::import_save(app, s("id"), s("path")).await.and_then(val),
        "open_log" => crate::open_log(app).and_then(val),
        "mii_list" => Ok(crate::mii_editor::list(&app)),
        "mii_new" => Ok(crate::mii_editor::new_mii(a["female"].as_bool().unwrap_or(false))),
        "mii_render" => {
            let values: Vec<u8> = serde_json::from_value(a["values"].clone()).unwrap_or_default();
            crate::mii_editor::render(&app, a["mii"].clone(), a["size"].as_u64().unwrap_or(256), a["yaw"].as_f64().unwrap_or(0.0) as f32, a["cam"].as_u64().unwrap_or(0) as usize, opt("field"), values).await
        }
        "mii_save" => crate::mii_editor::save(&app, a["miis"].clone(), a["deleted"].clone()),
        "mii_romm_push" => crate::mii_editor::romm_push(&app, a["miis"].clone()).await,
        "mii_romm_pull" => crate::mii_editor::romm_pull(&app).await,
        "rom_download" => crate::downloads::start(app, a["romId"].as_u64().unwrap_or(0)).and_then(val),
        "rom_download_pause" => {
            crate::downloads::pause(a["romId"].as_u64().unwrap_or(0));
            val(())
        }
        "rom_download_cancel" => {
            crate::downloads::cancel(&app, a["romId"].as_u64().unwrap_or(0));
            val(())
        }
        "rom_downloads" => val(json!({ "jobs": crate::downloads::list(&app), "local": crate::downloads::local(&app), "cached": crate::downloads::cached(&app) })),
        "rom_local_delete" => crate::downloads::delete_local(&app, a["romId"].as_u64().unwrap_or(0)).await.and_then(val),
        "update_status" => val(crate::updater::status()),
        "update_check" => crate::updater::check_now(&app).await.and_then(val),
        "update_later" => val(crate::updater::postpone()),
        "update_install" => crate::updater::install(&app).await.and_then(val),
        "update_download" => crate::updater::download(&app).await.and_then(val),
        "update_apply" => crate::updater::apply(&app).and_then(val),
        "phone_status" => val(crate::phone_status(app)),
        "phone_forget" => crate::phone_forget(app).and_then(val),
        "phone_set_player" => {
            crate::phone_set_player(a["id"].as_u64().unwrap_or(0), a["player"].as_u64().unwrap_or(1) as u8);
            Ok(Value::Null)
        }
        "phone_set_bt_player" => {
            let player = a["player"].as_u64().filter(|p| *p > 0).map(|p| p as u8);
            crate::phone_set_bt_player(app, s("name"), player).and_then(val)
        }
        "install_vigem" => crate::install_vigem(app).await.and_then(val),
        "phone_server_code" => crate::phone_server_code(app).await,
        "image_cache_size" => val(crate::image_cache_size(app)),
        "image_cache_clear" => crate::image_cache_clear(app).and_then(val),
        "set_pad_enabled" => crate::set_pad_enabled(app, s("key"), a["on"].as_bool().unwrap_or(true)).and_then(val),
        "rename_pad" => crate::rename_pad(app, s("key")).and_then(val),
        "detect_controllers" => crate::detect_controllers(app).await.and_then(val),
        "set_pad_order" => {
            let order: Vec<String> = serde_json::from_value(a["order"].clone()).unwrap_or_default();
            crate::set_pad_order(app, order).and_then(val)
        }
        "switch_keys_status" => val(crate::switch_keys_status(app)),
        "import_switch_keys" => crate::import_switch_keys(app, s("path")).and_then(val),
        "game_settings" => crate::game_settings(app, a["romId"].as_u64().unwrap_or(0), s("platform")).await.and_then(val),
        "set_game_settings" => {
            let settings = serde_json::from_value(a["settings"].clone()).map_err(|e| e.to_string())?;
            crate::set_game_settings(app, a["romId"].as_u64().unwrap_or(0), settings).and_then(val)
        }
        "open_emulator" => crate::open_emulator(app, s("platform"), opt("emulator"), a["romId"].as_u64()).and_then(val),
        "game_channel" => val(crate::game_channel(app, a["romId"].as_u64().unwrap_or(0), s("platform"))),
        "set_game_channel" => crate::set_game_channel(app, a["romId"].as_u64().unwrap_or(0), opt("channel")).and_then(val),
        "set_emulator_channel" => crate::set_emulator_channel(app, s("id"), a["nightly"].as_bool().unwrap_or(false)).and_then(val),
        "netplay_users" => crate::netplay_users(app).await.and_then(val),
        "netplay_invites" => crate::netplay_invites(app).await.and_then(val),
        "netplay_support" => val(crate::netplay_support(app, s("platform"))),
        "controls_layout" => val(crate::controls_layout(app, a["romId"].as_u64().unwrap_or(0), s("platform"))),
        // Dev builds: opens the menu as Select + Start would (tests without a pad).
        #[cfg(debug_assertions)]
        "ingame_test_open" => {
            let pid = crate::gamepad::running_pid().ok_or("aucun jeu en cours")?;
            crate::ingame::open(&app, pid);
            val(true)
        }
        "ingame" => {
            let (app, what) = (app.clone(), s("action"));
            tauri::async_runtime::spawn_blocking(move || crate::ingame::act(&app, &what)).await.map_err(|e| e.to_string())?.and_then(val)
        }
        "pick_path" => val(crate::pick_path(app, a["directory"].as_bool().unwrap_or(false), s("title")).await),
        _ => Err(format!("commande inconnue : {name}")),
    }
}
