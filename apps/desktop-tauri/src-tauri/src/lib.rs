mod logger;

use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::{PermissionKind, PermissionResponse},
    AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

pub const PUSH_TO_TALK_LABEL: &str = "Control+Shift+Space";
const LIGHT_ICON: &[u8] = include_bytes!("../icons/icon.png");
const DARK_ICON: &[u8] = include_bytes!("../icons/icon-dark.png");

/// Bridge exposed to the existing web client as `window.sohbatDesktop`,
/// matching the Electron preload contract in apps/web/src/lib/bridges.ts.
/// Push-to-talk arrives as the DOM event `sohbat:push-to-talk`.
const INIT_SCRIPT: &str = r#"
window.sohbatDesktop = {
  onPushToTalk: function (cb) {
    var listener = function () { cb(); };
    window.addEventListener('sohbat:push-to-talk', listener);
    return function () { window.removeEventListener('sohbat:push-to-talk', listener); };
  },
  setAppIcon: function (variant) {
    return window.__TAURI_INTERNALS__.invoke('set_app_icon', { variant: variant });
  },
  setCallActive: function (active) {
    return window.__TAURI_INTERNALS__.invoke('set_call_active', { active: active });
  },
  openMicSettings: function () {
    return window.__TAURI_INTERNALS__.invoke('open_mic_settings');
  }
};
"#;

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn set_app_icon(app: AppHandle, variant: String) -> Result<bool, String> {
    let bytes = if variant == "dark" {
        DARK_ICON
    } else {
        LIGHT_ICON
    };
    let icon = Image::from_bytes(bytes).map_err(|e| e.to_string())?;
    if let Some(tray) = app.tray_by_id("main") {
        tray.set_icon(Some(icon.clone()))
            .map_err(|e| e.to_string())?;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_icon(icon);
    }
    logger::log("info", "app_icon", &format!("icon variant={variant}"));
    Ok(true)
}

#[tauri::command]
fn set_call_active(active: bool) -> bool {
    // The tray-hidden window stays alive, so the WebRTC call keeps running.
    // No OS suspension blocker is needed on Windows for a hidden webview.
    logger::log("info", "call_active", &format!("active={active}"));
    true
}

#[tauri::command]
fn open_mic_settings() -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:privacy-microphone"])
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg("gnome-control-center")
            .spawn()
            .is_ok()
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// Linux: WebKitGTK ships media-stream/WebRTC off by default, leaving
/// navigator.mediaDevices undefined. Enable both and allow the resulting
/// user-media permission request. Windows is the primary target; Linux
/// voice still needs a real-device test.
#[cfg(target_os = "linux")]
fn allow_microphone(window: &tauri::WebviewWindow) {
    use webkit2gtk::{PermissionRequestExt, SettingsExt, WebViewExt};
    let result = window.with_webview(|webview| {
        let view = webview.inner();
        if let Some(settings) = view.settings() {
            settings.set_enable_media_stream(true);
            settings.set_enable_webrtc(true);
        }
        view.connect_permission_request(|_, request| {
            request.allow();
            true
        });
    });
    if let Err(e) = result {
        logger::log("error", "with_webview", &format!("{e}"));
    }
}

#[cfg(not(target_os = "linux"))]
fn allow_microphone(_window: &tauri::WebviewWindow) {}

pub fn run() {
    let push_to_talk = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space);

    tauri::Builder::default()
        // Single instance must be registered first.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if shortcut == &push_to_talk && event.state() == ShortcutState::Pressed {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window
                                .eval("window.dispatchEvent(new Event('sohbat:push-to-talk'))");
                        }
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            set_app_icon,
            set_call_active,
            open_mic_settings
        ])
        .setup(move |app| {
            if let Ok(dir) = app.path().app_log_dir() {
                logger::init(dir);
            }

            let window =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("SohBat")
                    .inner_size(1180.0, 780.0)
                    .min_inner_size(900.0, 600.0)
                    .initialization_script(INIT_SCRIPT)
                    .on_permission_request(|_, kind| match kind {
                        PermissionKind::Microphone => PermissionResponse::Allow,
                        _ => PermissionResponse::Default,
                    })
                    .build()?;
            allow_microphone(&window);

            // Close and minimize hide to tray so an ongoing call continues.
            let hide_window = window.clone();
            window.on_window_event(move |event| match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let _ = hide_window.hide();
                    logger::log("info", "window_hidden", "close requested, hidden to tray");
                }
                WindowEvent::Resized(_) => {
                    if hide_window.is_minimized().unwrap_or(false) {
                        let _ = hide_window.unminimize();
                        let _ = hide_window.hide();
                        logger::log("info", "window_hidden", "minimized, hidden to tray");
                    }
                }
                _ => {}
            });

            let show = MenuItem::with_id(app, "show", "نمایش صحبت", true, None::<&str>)?;
            let logs = MenuItem::with_id(app, "logs", "باز کردن پوشه لاگ‌ها", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "خروج", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &logs, &quit])?;

            TrayIconBuilder::with_id("main")
                .icon(Image::from_bytes(LIGHT_ICON)?)
                .tooltip("SohBat")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main(app),
                    "logs" => {
                        if let Some(dir) = logger::log_dir() {
                            #[cfg(windows)]
                            let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                            #[cfg(target_os = "macos")]
                            let _ = std::process::Command::new("open").arg(&dir).spawn();
                            #[cfg(target_os = "linux")]
                            let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
                        }
                    }
                    "quit" => {
                        logger::log("info", "app_quit", "quit from tray");
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            match app.global_shortcut().register(push_to_talk) {
                Ok(()) => logger::log("info", "shortcut_registered", PUSH_TO_TALK_LABEL),
                Err(e) => logger::log("warn", "shortcut_failed", &format!("{e}")),
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running SohBat desktop");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_to_talk_is_ctrl_shift_space() {
        assert_eq!(PUSH_TO_TALK_LABEL, "Control+Shift+Space");
        let shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space);
        assert_eq!(shortcut.key, Code::Space);
    }

    #[test]
    fn bridge_matches_web_contract() {
        assert!(INIT_SCRIPT.contains("sohbatDesktop"));
        assert!(INIT_SCRIPT.contains("sohbat:push-to-talk"));
    }
}
