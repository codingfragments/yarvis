use std::path::PathBuf;
use std::process::Command;
use tauri::{AppHandle, Manager};
use yarvis_core::db::{default_db_path, expand_tilde, open_and_migrate};
use yarvis_core::feedback::{
    create_feedback, delete_feedback, export_feedback_markdown, feedback_counts, list_feedback,
    update_feedback, CreateFeedbackInput, FeedbackCounts, FeedbackItem, UpdateFeedbackInput,
};

fn resolve_db(db_path: Option<String>) -> PathBuf {
    match db_path {
        Some(p) if !p.trim().is_empty() => expand_tilde(p.trim()),
        _ => default_db_path(),
    }
}

fn feedback_dir() -> Result<PathBuf, String> {
    let dir = expand_tilde("~/.yarvis/feedback");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Failed to create feedback dir: {e}"))?;
    Ok(dir)
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[tauri::command]
pub fn feedback_create(
    db_path: Option<String>,
    input: CreateFeedbackInput,
) -> Result<FeedbackItem, String> {
    let conn = open_and_migrate(&resolve_db(db_path)).map_err(|e| e.to_string())?;
    create_feedback(&conn, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn feedback_list(
    db_path: Option<String>,
    status: Option<String>,
    kind: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<FeedbackItem>, String> {
    let conn = open_and_migrate(&resolve_db(db_path)).map_err(|e| e.to_string())?;
    list_feedback(&conn, status.as_deref(), kind.as_deref(), limit).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn feedback_counts_cmd(db_path: Option<String>) -> Result<FeedbackCounts, String> {
    let conn = open_and_migrate(&resolve_db(db_path)).map_err(|e| e.to_string())?;
    feedback_counts(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn feedback_update(
    db_path: Option<String>,
    id: i64,
    input: UpdateFeedbackInput,
) -> Result<FeedbackItem, String> {
    let conn = open_and_migrate(&resolve_db(db_path)).map_err(|e| e.to_string())?;
    update_feedback(&conn, id, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn feedback_delete(db_path: Option<String>, id: i64) -> Result<bool, String> {
    let conn = open_and_migrate(&resolve_db(db_path)).map_err(|e| e.to_string())?;
    delete_feedback(&conn, id, true).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn feedback_export_md(
    db_path: Option<String>,
    status: Option<String>,
    kind: Option<String>,
) -> Result<String, String> {
    let conn = open_and_migrate(&resolve_db(db_path)).map_err(|e| e.to_string())?;
    export_feedback_markdown(&conn, status.as_deref(), kind.as_deref()).map_err(|e| e.to_string())
}

/// Capture the current Yarvis main window bounds cleanly into ~/.yarvis/feedback/shot-<ts>.png.
#[tauri::command]
pub fn feedback_capture_screenshot(app: AppHandle) -> Result<String, String> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        return Err("Window screenshots are currently supported on macOS only.".into());
    }

    #[cfg(target_os = "macos")]
    {
        let main = app
            .get_webview_window("main")
            .ok_or_else(|| "Main Yarvis window not found".to_string())?;
        let scale = main.scale_factor().unwrap_or(2.0);
        let pos = main
            .outer_position()
            .map_err(|e| format!("Could not read window position: {e}"))?;
        let size = main
            .outer_size()
            .map_err(|e| format!("Could not read window size: {e}"))?;

        let x = (pos.x as f64 / scale).round() as i32;
        let y = (pos.y as f64 / scale).round() as i32;
        let w = (size.width as f64 / scale).round().max(100.0) as i32;
        let h = (size.height as f64 / scale).round().max(100.0) as i32;

        let dir = feedback_dir()?;
        let ts = chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f");
        let out_path = dir.join(format!("shot-{ts}.png"));

        let rect_arg = format!("{x},{y},{w},{h}");
        let output = Command::new("/usr/sbin/screencapture")
            .args(["-x", "-R", &rect_arg, out_path.to_string_lossy().as_ref()])
            .output()
            .map_err(|e| format!("Failed to run screencapture: {e}"))?;

        if !output.status.success() || !out_path.exists() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "Screenshot failed (allow Yarvis in macOS System Settings → Privacy & Security → Screen Recording). {}",
                stderr.trim()
            ));
        }

        Ok(out_path.to_string_lossy().to_string())
    }
}

#[tauri::command]
pub fn feedback_read_screenshot_data_url(path: String) -> Result<String, String> {
    let base = feedback_dir()?
        .canonicalize()
        .map_err(|e| format!("Failed to resolve feedback dir: {e}"))?;
    let target = PathBuf::from(&path)
        .canonicalize()
        .map_err(|e| format!("Screenshot not found: {e}"))?;
    if !target.starts_with(&base) {
        return Err("Refusing to read screenshot outside ~/.yarvis/feedback/".into());
    }
    let bytes = std::fs::read(&target).map_err(|e| format!("Failed to read screenshot: {e}"))?;
    Ok(format!("data:image/png;base64,{}", encode_base64(&bytes)))
}

#[tauri::command]
pub fn feedback_discard_screenshot(path: String) -> Result<(), String> {
    let base = feedback_dir()?
        .canonicalize()
        .map_err(|e| format!("Failed to resolve feedback dir: {e}"))?;
    let target = PathBuf::from(&path);
    if !target.exists() {
        return Ok(());
    }
    let canon = target
        .canonicalize()
        .map_err(|e| format!("Failed to resolve screenshot: {e}"))?;
    if !canon.starts_with(&base) {
        return Err("Refusing to delete file outside ~/.yarvis/feedback/".into());
    }
    let _ = std::fs::remove_file(canon);
    Ok(())
}
