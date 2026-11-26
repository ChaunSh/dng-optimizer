use dng_core::model::*;
use dng_core::pipeline;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};

#[derive(Default)]
struct AppState {
    cancel: Mutex<Option<Arc<AtomicBool>>>,
    initial_folder: Mutex<Option<String>>,
}

fn fresh_cancel(state: &State<'_, AppState>) -> Result<Arc<AtomicBool>, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    let mut slot = state
        .cancel
        .lock()
        .map_err(|_| "内部状态锁定失败".to_string())?;
    *slot = Some(cancel.clone());
    Ok(cancel)
}

#[tauri::command]
async fn analyze_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    folder: String,
    options: Options,
) -> Result<Analysis, String> {
    let cancel = fresh_cancel(&state)?;
    let app2 = app.clone();
    let folder2 = folder.clone();
    tauri::async_runtime::spawn_blocking(move || {
        pipeline::analyze(Path::new(&folder2), &options, &cancel, |p| {
            let _ = app2.emit("scan:progress", p);
        })
    })
    .await
    .map_err(|e| format!("分析线程异常：{e}"))?
}

#[tauri::command]
async fn execute_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<SelectedItem>,
    options: Options,
) -> Result<Report, String> {
    if items.is_empty() {
        return Err("没有选中需要处理的项目".to_string());
    }
    let cancel = fresh_cancel(&state)?;
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        pipeline::execute(&items, &options, &cancel, |p| {
            let _ = app2.emit("job:progress", p);
        })
    })
    .await
    .map_err(|e| format!("执行线程异常：{e}"))
}

#[tauri::command]
fn cancel_current(state: State<'_, AppState>) {
    if let Ok(slot) = state.cancel.lock() {
        if let Some(cancel) = slot.as_ref() {
            cancel.store(true, Ordering::SeqCst);
        }
    }
}

#[tauri::command]
async fn load_thumbnails(dng_path: String, jpg_path: Option<String>) -> Result<Thumbs, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jpg = jpg_path.as_deref().map(PathBuf::from);
        pipeline::thumbnails(Path::new(&dng_path), jpg.as_deref())
    })
    .await
    .map_err(|e| format!("缩略图线程异常：{e}"))
}

#[tauri::command]
fn initial_folder(state: State<'_, AppState>) -> Option<String> {
    state
        .initial_folder
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    let target = PathBuf::from(&path);
    if !target.exists() {
        return Err("路径不存在".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("explorer.exe");
        if target.is_file() {
            cmd.arg("/select,");
            cmd.arg(&path);
        } else {
            cmd.arg(&path);
        }
        cmd.creation_flags(0x0800_0000);
        cmd.spawn().map_err(|e| format!("无法打开资源管理器：{e}"))?;
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("当前平台尚不支持打开资源管理器".to_string())
    }
}

fn startup_folder() -> Option<String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        let candidate = if arg == "--folder" || arg == "-f" {
            i += 1;
            args.get(i).cloned()
        } else if let Some(rest) = arg.strip_prefix("--folder=") {
            Some(rest.to_string())
        } else if !arg.starts_with('-') {
            Some(arg.clone())
        } else {
            None
        };
        if let Some(path) = candidate {
            if Path::new(&path).is_dir() {
                return Some(path);
            }
        }
        i += 1;
    }
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let folder = startup_folder();
    let state = AppState {
        cancel: Mutex::new(None),
        initial_folder: Mutex::new(folder),
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            analyze_folder,
            execute_plan,
            cancel_current,
            load_thumbnails,
            initial_folder,
            reveal_path
        ])
        .run(tauri::generate_context!())
        .expect("DNG Optimizer failed to start");
}
