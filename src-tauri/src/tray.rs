use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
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
    win.on_window_event(move |event| {
        if let WindowEvent::Focused(false) = event {
            let _ = win_clone.hide();
        }
    });

    Ok(win)
}

fn position_popover_under_tray(pop: &WebviewWindow, rect: &Rect) {
    let scale = pop.scale_factor().unwrap_or(2.0);
    let icon_pos = rect.position.to_physical::<f64>(scale);
    let icon_size = rect.size.to_physical::<f64>(scale);
    let pop_w_phys = POPOVER_W * scale;

    let mut x = icon_pos.x + (icon_size.width / 2.0) - (pop_w_phys / 2.0);
    let y = icon_pos.y + icon_size.height + (6.0 * scale);

    // Keep inside active monitor horizontal bounds
    if let Ok(Some(mon)) = pop.current_monitor() {
        let m_pos = mon.position();
        let m_size = mon.size();
        let min_x = m_pos.x as f64 + 8.0 * scale;
        let max_x = (m_pos.x + m_size.width as i32) as f64 - pop_w_phys - 8.0 * scale;
        x = x.clamp(min_x, max_x.max(min_x));
    }

    let _ = pop.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

fn toggle_popover(app: &AppHandle, rect: &Rect) {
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
    let briefings_item = MenuItemBuilder::with_id("briefings", "Briefings").build(app)?;
    let learning_item = MenuItemBuilder::with_id("learning", "Learning").build(app)?;
    let setup_item = MenuItemBuilder::with_id("config", "Briefing Setup").build(app)?;
    let settings_item = MenuItemBuilder::with_id("settings", "Settings").build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "Quit Yarvis").build(app)?;

    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;

    let menu = MenuBuilder::new(app)
        .items(&[
            &open_item,
            &sep1,
            &dash_item,
            &cal_item,
            &review_item,
            &briefings_item,
            &learning_item,
            &setup_item,
            &settings_item,
            &sep2,
            &quit_item,
        ])
        .build()?;

    let icon = Image::from_bytes(include_bytes!("../icons/tray-template.png"))?;

    TrayIconBuilder::with_id("yarvis-tray")
        .icon(icon)
        .icon_as_template(true)
        .tooltip("Yarvis — Click for quick search & shortcuts")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => {
                hide_popover(app);
                show_main_window(app);
            }
            "dashboard" => focus_main_and_navigate(app, "/dashboard", None),
            "calendar" => focus_main_and_navigate(app, "/dashboard#calendar", None),
            "review" => focus_main_and_navigate(app, "/dashboard/review", None),
            "briefings" => focus_main_and_navigate(app, "/briefings", None),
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
        "calendar_event" => "/dashboard#calendar",
        "email_item" => "/dashboard#email",
        "slack_channel" | "slack_message" | "slack_dm" => "/dashboard#slack",
        "intel_item" | "tracked_topic" => "/dashboard#research",
        _ => "/dashboard",
    };
    focus_main_and_navigate(&app, route, Some(hit));
}

#[tauri::command]
pub fn tray_hide_popover(app: AppHandle) {
    hide_popover(&app);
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
