#[cfg(not(target_os = "android"))]
mod native {
    use serde_json::{json, Value};
    use std::{fs, path::{Path, PathBuf}, time::UNIX_EPOCH};
    use tauri::{AppHandle, Manager};

    fn config(app: &AppHandle) -> Result<PathBuf, String> {
        let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(dir.join("folder.txt"))
    }
    fn saved(app: &AppHandle) -> Option<PathBuf> {
        fs::read_to_string(config(app).ok()?).ok().map(PathBuf::from)
    }
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<Value>, skipped: &mut u32) {
        let Ok(entries) = fs::read_dir(dir) else { *skipped += 1; return };
        for entry in entries {
            let Ok(entry) = entry else { *skipped += 1; continue };
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else { *skipped += 1; continue };
            let path = format!("{prefix}/{name}");
            if kind.is_dir() {
                walk(&entry.path(), &path, out, skipped);
            } else if kind.is_file() && name.to_lowercase().ends_with(".pdf") {
                let Ok(meta) = entry.metadata() else { *skipped += 1; continue };
                let modified = meta.modified().ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_millis() as u64);
                // id is the path without the root folder name
                let id = path.split_once('/').map_or("", |p| p.1).to_string();
                out.push(json!({"id": id, "name": name, "path": path, "modified": modified, "size": meta.len()}));
            }
        }
    }
    fn scan(root: Option<PathBuf>) -> Result<Value, String> {
        let Some(root) = root else { return Ok(json!({"connected": false})) };
        let folder = root.file_name().map_or_else(|| root.display().to_string(), |n| n.to_string_lossy().into_owned());
        if !root.is_dir() {
            return Ok(json!({"folder": folder, "connected": false, "warning": "Folder is unavailable. Reconnect it."}));
        }
        let (mut records, mut skipped) = (Vec::new(), 0);
        walk(&root, &folder, &mut records, &mut skipped);
        let warning = if skipped > 0 { format!("{skipped} unreadable item(s) skipped.") } else { String::new() };
        Ok(json!({"folder": folder, "records": records, "connected": true, "warning": warning}))
    }
    async fn scan_saved(app: AppHandle) -> Result<Value, String> {
        tauri::async_runtime::spawn_blocking(move || scan(saved(&app))).await.map_err(|e| e.to_string())?
    }

    #[tauri::command]
    pub async fn state(app: AppHandle) -> Result<Value, String> { scan_saved(app).await }
    #[tauri::command]
    pub async fn refresh(app: AppHandle) -> Result<Value, String> { scan_saved(app).await }
    #[tauri::command]
    pub async fn choose(app: AppHandle) -> Result<Value, String> {
        let Some(dir) = rfd::AsyncFileDialog::new().pick_folder().await else { return Ok(json!({"cancelled": true})) };
        let dir = dir.path().to_str().ok_or("Unsupported folder path.")?;
        fs::write(config(&app)?, dir).map_err(|e| e.to_string())?;
        scan_saved(app).await
    }
    #[tauri::command]
    pub fn disconnect(app: AppHandle) -> Result<Value, String> {
        let _ = fs::remove_file(config(&app)?);
        scan(None)
    }
    #[tauri::command]
    pub fn open_pdf(app: AppHandle, id: String) -> Result<(), String> {
        let root = saved(&app).ok_or("No folder connected.")?;
        let root = root.canonicalize().map_err(|e| e.to_string())?;
        let file = root.join(&id).canonicalize().map_err(|_| "File not found. Refresh the folder.")?;
        let pdf = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        if !pdf || !file.starts_with(&root) { return Err("Not a PDF in this folder.".into()) }
        // canonicalize adds a \\?\ prefix on Windows that some PDF readers reject
        let text = file.to_string_lossy();
        let text = match text.strip_prefix(r"\\?\UNC\") {
            Some(rest) => format!(r"\\{rest}"),
            None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
        };
        open::that_detached(text).map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "android")]
mod native {
    use serde_json::{json, Value};
    use tauri::{plugin::{Builder, PluginHandle, TauriPlugin}, AppHandle, Manager, Wry};

    struct Folder(PluginHandle<Wry>);

    pub fn plugin() -> TauriPlugin<Wry> {
        Builder::new("folder").setup(|app, api| {
            let handle = api.register_android_plugin("com.raynor.drawingfinder", "FolderPlugin")?;
            app.manage(Folder(handle));
            Ok(())
        }).build()
    }
    async fn call(app: AppHandle, name: &'static str, args: Value) -> Result<Value, String> {
        tauri::async_runtime::spawn_blocking(move || {
            app.state::<Folder>().0.run_mobile_plugin::<Value>(name, args).map_err(|e| e.to_string())
        }).await.map_err(|e| e.to_string())?
    }
    #[tauri::command]
    pub async fn state(app: AppHandle) -> Result<Value, String> { call(app, "scan", json!({})).await }
    #[tauri::command]
    pub async fn refresh(app: AppHandle) -> Result<Value, String> { call(app, "scan", json!({})).await }
    #[tauri::command]
    pub async fn choose(app: AppHandle) -> Result<Value, String> { call(app, "choose", json!({})).await }
    #[tauri::command]
    pub async fn disconnect(app: AppHandle) -> Result<Value, String> { call(app, "disconnect", json!({})).await }
    #[tauri::command]
    pub async fn open_pdf(app: AppHandle, id: String) -> Result<Value, String> { call(app, "open", json!({"id": id})).await }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(native::plugin());
    builder
        .invoke_handler(tauri::generate_handler![native::state, native::refresh, native::choose, native::disconnect, native::open_pdf])
        .run(tauri::generate_context!())
        .expect("failed to start Drawing Finder");
}
