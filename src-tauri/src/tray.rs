use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use std::time::{Duration, Instant};
use tauri::{
    image::Image,
    menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, Rect, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;
use yarvis_core::models::SearchHit;

pub const TRAY_POPOVER_LABEL: &str = "tray-popover";
const POPOVER_W: f64 = 390.0;
const POPOVER_H: f64 = 480.0;

pub struct AppQuitFlag(pub AtomicBool);

impl Default for AppQuitFlag {
    fn default() -> Self {
        Self(AtomicBool::new(false))
    }
}

/// Tracks the last time the popover auto-hid on focus loss so clicking the tray
/// icon while the popover is open dismisses it instead of immediately reopening it.
pub struct TrayPopoverState {
    last_blur_hide: Mutex<Option<Instant>>,
}

impl Default for TrayPopoverState {
    fn default() -> Self {
        Self {
            last_blur_hide: Mutex::new(None),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TrayNavigatePayload {
    pub route: String,
    pub search_hit: Option<SearchHit>,
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
}

pub fn hide_popover(app: &AppHandle) {
    if let Some(pop) = app.get_webview_window(TRAY_POPOVER_LABEL) {
        let _ = pop.hide();
    }
}

pub fn focus_main_and_navigate(app: &AppHandle, route: &str, search_hit: Option<SearchHit>) {
    hide_popover(app);
    show_main_window(app);
    let _ = app.emit(
        "tray:navigate",
        TrayNavigatePayload {
            route: route.to_string(),
            search_hit,
        },
    );
}

fn ensure_popover_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(existing) = app.get_webview_window(TRAY_POPOVER_LABEL) {
        return Ok(existing);
    }

    let win = WebviewWindowBuilder::new(
        app,
        TRAY_POPOVER_LABEL,
        WebviewUrl::App("/tray".into()),
    )
    .title("Yarvis Quick Menu")
    .inner_size(POPOVER_W, POPOVER_H)
    .resizable(false)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .build()?;

    let win_clone = win.clone();
    let app_clone = app.clone();
    win.on_window_event(move |event| {
        if let WindowEvent::Focused(false) = event {
            if win_clone.is_visible().unwrap_or(false) {
                let _ = win_clone.hide();
                if let Some(state) = app_clone.try_state::<TrayPopoverState>() {
                    if let Ok(mut guard) = state.last_blur_hide.lock() {
                        *guard = Some(Instant::now());
                    }
                }
            }
        }
    });

    Ok(win)
}

fn position_popover_under_tray(pop: &WebviewWindow, rect: &Rect) {
    // Prefer the monitor that actually contains the clicked tray icon (multi-monitor safe)
    let fallback_scale = pop.scale_factor().unwrap_or(2.0);
    let raw_pos = rect.position.to_physical::<f64>(fallback_scale);
    let target_monitor = pop
        .available_monitors()
        .ok()
        .and_then(|mons| {
            mons.into_iter().find(|m| {
                let mp = m.position();
                let ms = m.size();
                let x0 = mp.x as f64;
                let y0 = mp.y as f64;
                let x1 = x0 + ms.width as f64;
                let y1 = y0 + ms.height as f64;
                raw_pos.x >= x0 && raw_pos.x <= x1 && raw_pos.y >= y0 && raw_pos.y <= y1
            })
        })
        .or_else(|| pop.current_monitor().ok().flatten());

    let scale = target_monitor
        .as_ref()
        .map(|m| m.scale_factor())
        .unwrap_or(fallback_scale);
    let icon_pos = rect.position.to_physical::<f64>(scale);
    let icon_size = rect.size.to_physical::<f64>(scale);
    let pop_w_phys = POPOVER_W * scale;

    let mut x = icon_pos.x + (icon_size.width / 2.0) - (pop_w_phys / 2.0);
    let y = icon_pos.y + icon_size.height + (6.0 * scale);

    if let Some(mon) = target_monitor {
        let m_pos = mon.position();
        let m_size = mon.size();
        let min_x = m_pos.x as f64 + 8.0 * scale;
        let max_x = (m_pos.x + m_size.width as i32) as f64 - pop_w_phys - 8.0 * scale;
        x = x.clamp(min_x, max_x.max(min_x));
    }

    let _ = pop.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

fn toggle_popover(app: &AppHandle, rect: &Rect) {
    // If focus-loss just hid the popover moments ago (user clicked tray icon to dismiss),
    // consume this click instead of immediately reopening it.
    if let Some(state) = app.try_state::<TrayPopoverState>() {
        if let Ok(mut guard) = state.last_blur_hide.lock() {
            if let Some(ts) = *guard {
                if ts.elapsed() < Duration::from_millis(250) {
                    *guard = None;
                    return;
                }
            }
        }
    }

    let Ok(pop) = ensure_popover_window(app) else {
        return;
    };
    if pop.is_visible().unwrap_or(false) {
        let _ = pop.hide();
    } else {
        position_popover_under_tray(&pop, rect);
        let _ = pop.show();
        let _ = pop.set_focus();
        let _ = pop.emit("tray:shown", ());
    }
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open_item = MenuItemBuilder::with_id("open", "Open Yarvis").build(app)?;
    let dash_item = MenuItemBuilder::with_id("dashboard", "Dashboard").build(app)?;
    let cal_item = MenuItemBuilder::with_id("calendar", "Calendar").build(app)?;
    let review_item = MenuItemBuilder::with_id("review", "Weekly Review").build(app)?;
    let tasks_item = MenuItemBuilder::with_id("tasks", "Tasks & Qs").build(app)?;
    let trackers_item = MenuItemBuilder::with_id("trackers", "All Ask Trackers").build(app)?;
    let oli_item = MenuItemBuilder::with_id("oli", "Oli Tracker").build(app)?;
    let learning_item = MenuItemBuilder::with_id("learning", "Learning").build(app)?;
    let setup_item = MenuItemBuilder::with_id("config", "Briefing Setup").build(app)?;
    let feedback_item = MenuItemBuilder::with_id("feedback", "Capture Feedback…").build(app)?;
    let settings_item = MenuItemBuilder::with_id("settings", "Settings").build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "Quit Yarvis").build(app)?;

    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;

    let menu = MenuBuilder::new(app)
        .items(&[
            &open_item,
            &feedback_item,
            &sep1,
            &dash_item,
            &cal_item,
            &review_item,
            &tasks_item,
            &trackers_item,
            &oli_item,
            &learning_item,
            &setup_item,
            &settings_item,
            &sep2,
            &quit_item,
        ])
        .build()?;

    let icon = Image::from_bytes(include_bytes!("../icons/tray-template.png"))?;

    TrayIconBuilder::with_id("yarvis-tray")
        .icon_templated(icon)
        .autosave_name("com.yarvis.app.tray")
        .tooltip("Yarvis — Click for quick search & shortcuts")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => {
                hide_popover(app);
                show_main_window(app);
            }
            "feedback" => {
                hide_popover(app);
                show_main_window(app);
                let _ = app.emit("tray:open-feedback", ());
            }
            "dashboard" => focus_main_and_navigate(app, "/dashboard", None),
            "calendar" => focus_main_and_navigate(app, "/dashboard#calendar", None),
            "review" => focus_main_and_navigate(app, "/dashboard/review", None),
            "tasks" => focus_main_and_navigate(app, "/dashboard#tasks", None),
            "trackers" => focus_main_and_navigate(app, "/trackers", None),
            "oli" => focus_main_and_navigate(app, "/trackers/oli", None),
            "learning" => focus_main_and_navigate(app, "/learning", None),
            "config" => focus_main_and_navigate(app, "/dashboard/config?from=dashboard", None),
            "settings" => focus_main_and_navigate(app, "/settings", None),
            "quit" => {
                if let Some(flag) = app.try_state::<AppQuitFlag>() {
                    flag.0.store(true, Ordering::SeqCst);
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                toggle_popover(tray.app_handle(), &rect);
            }
        })
        .build(app)?;

    Ok(())
}

#[tauri::command]
pub fn tray_open_route(app: AppHandle, route: String) {
    focus_main_and_navigate(&app, &route, None);
}

#[tauri::command]
pub fn tray_open_search_hit(app: AppHandle, hit: SearchHit) {
    let route = match hit.entity_type.as_str() {
        "calendar_event" => "/dashboard#calendar".to_string(),
        "email_item" => "/dashboard#email".to_string(),
        "slack_channel" | "slack_message" | "slack_dm" => "/dashboard#slack".to_string(),
        "intel_item" | "tracked_topic" => "/dashboard#research".to_string(),
        "oli_ask" => {
            if hit.tab.starts_with("trackers/") {
                format!("/{}", hit.tab)
            } else {
                "/trackers".to_string()
            }
        }
        _ => "/dashboard".to_string(),
    };
    focus_main_and_navigate(&app, &route, Some(hit));
}

#[tauri::command]
pub fn tray_hide_popover(app: AppHandle) {
    hide_popover(&app);
}

#[tauri::command]
pub fn tray_open_feedback(app: AppHandle) {
    hide_popover(&app);
    show_main_window(&app);
    let _ = app.emit("tray:open-feedback", ());
}

#[tauri::command]
pub fn send_test_notification(app: AppHandle) -> Result<(), String> {
    app.notification()
        .builder()
        .title("Yarvis Notifications Active")
        .body("Critical todos, VIP messages, and schedule conflicts will notify you here.")
        .show()
        .map_err(|e| format!("Failed to send notification: {e}"))
}
