use tauri::{Emitter, Manager};
use crate::config;
use crate::logger;
use fichub_metadata::models::Fanfic;
use fichub_metadata::db::Db;

fn get_db_path() -> Option<std::path::PathBuf> {
    let config = config::AppConfig::load();
    config.library_path.map(|p| fichub_metadata::db::db_path_for_library(&p))
}

#[tauri::command]
fn get_config() -> config::AppConfig {
    let cfg = config::AppConfig::load();
    tracing::info!("get_config called -> library_path={:?}, api_key_set={}", cfg.library_path, cfg.api_key.is_some());
    cfg
}

#[tauri::command]
fn save_config(config: config::AppConfig) -> Result<(), String> {
    config.save()
}

#[tauri::command]
fn get_all_fanfics() -> Vec<Fanfic> {
    if let Some(path) = get_db_path() {
        if let Ok(db) = Db::new(path) {
            return db.get_all_fanfics().unwrap_or_default();
        }
    }
    vec![]
}

#[tauri::command]
fn get_groups(mode: String) -> Vec<(String, i32)> {
    if let Some(path) = get_db_path() {
        if let Ok(db) = Db::new(path) {
            return db.get_groups(&mode).unwrap_or_default();
        }
    }
    vec![]
}

#[tauri::command]
fn get_fics_by_group(mode: String, name: String) -> Vec<Fanfic> {
    if let Some(path) = get_db_path() {
        if let Ok(db) = Db::new(path) {
            return db.get_fics_by_group(&mode, &name).unwrap_or_default();
        }
    }
    vec![]
}

#[tauri::command]
async fn download_fics(app: tauri::AppHandle, urls: Vec<String>, formats: Vec<String>) -> Result<(), String> {
    let client = fichub_core::api::FicHubClient::new(None);
    let db_path = get_db_path().ok_or("Library path not configured")?;
    let db = Db::new(db_path).map_err(|e| e.to_string())?;
    let config = config::AppConfig::load();
    let library_root = config.library_path.clone().unwrap_or_else(|| ".".to_string());

    for url in urls {
        match client.get_fic_metadata(&url).await {
            Ok(response) => {
                let mut fic: Fanfic = response.clone().into();
                let _ = db.insert_or_update_fanfic(&fic);

                if !formats.is_empty() && response.urls.is_some() {
                    let available_urls = response.urls.unwrap();
                    for fmt in &formats {
                        let download_url = match fmt.as_str() {
                            "epub" => available_urls.epub.as_ref(),
                            "mobi" => available_urls.mobi.as_ref(),
                            "pdf" => available_urls.pdf.as_ref(),
                            "html" => available_urls.html.as_ref(),
                            _ => None,
                        };

                        if let Some(d_url) = download_url {
                            let rel_path = fichub_core::config::construct_filename(&fic, &config.filename_format);
                            let final_path = std::path::PathBuf::from(&library_root).join(rel_path);

                            if let Some(parent) = final_path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }

                            match client.download_file(d_url, &final_path).await {
                                Ok(_) => {
                                    if fmt == "epub" {
                                        fic.file_path = Some(final_path.to_string_lossy().to_string());
                                        fic.file_hash = fic.remote_file_hash.clone();
                                        fic.remote_file_hash = None;
                                        let _ = db.insert_or_update_fanfic(&fic);
                                    }
                                }
                                Err(fichub_core::api::FicHubError::Api(api_err)) => {
                                    if api_err.err == -429 {
                                        let seconds = api_err.retry_after.unwrap_or(3600);
                                        let payload = serde_json::json!({ "seconds": seconds });
                                        let _ = app.emit("api_throttled", &payload);
                                        if let Some(window) = app.get_webview_window("main") {
                                            let _ = window.emit("api_throttled", &payload);
                                        }
                                        tracing::info!("Emitted api_throttled event (global + local to main)");
                                    }
                                    tracing::error!("API Error during download: {} (err: {})", api_err.msg, api_err.err);
                                    break;
                                }
                                Err(e) => {
                                    tracing::error!("Download failed for {}: {:?}", url, e);
                                }
                            }
                        }
                    }
                }
            }
            Err(fichub_core::api::FicHubError::Api(api_err)) => {
                if api_err.err == -429 {
                    let _ = app.emit("api-throttled", api_err.retry_after.unwrap_or(3600));
                }
                tracing::error!("API Error during metadata fetch: {} (err: {})", api_err.msg, api_err.err);
                break;
            }
            Err(e) => {
                tracing::warn!("fetch_updates: API call failed for {}", url);
            }
        }
    }
    let _ = app.emit("db-changed", ());
    Ok(())
}

#[tauri::command]
async fn fetch_updates(app: tauri::AppHandle, ids: Option<Vec<i32>>, force: bool, force_completed: bool) -> Result<(), String> {
    let client = fichub_core::api::FicHubClient::new(None);
    let db_path = get_db_path().ok_or("Library path not configured")?;
    let db = Db::new(db_path).map_err(|e| e.to_string())?;

    let fics = if let Some(target_ids) = ids {
        db.get_all_fanfics().unwrap_or_default()
            .into_iter()
            .filter(|f| target_ids.contains(&f.id.unwrap_or(-1)))
            .collect()
    } else {
        db.get_all_fanfics().unwrap_or_default()
    };

    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    for fic in fics {
        // Skip fics that are already complete — their metadata won't change
        if !force_completed && (
            fic.status.as_deref().map(|s| s.to_lowercase()).as_deref() == Some("complete") ||
            fic.status.as_deref().map(|s| s.to_lowercase()).as_deref() == Some("completed")
        ) {
            tracing::debug!("Skipping completed fic: {:?}", fic.title);
            continue;
        }
        if !force && fichub_metadata::db::is_checked_today(&fic.last_checked) {
            continue;
        }
        if let Some(source) = &fic.source {
            match client.get_fic_metadata(source).await {
                Ok(response) => {
                    let remote_fic: Fanfic = response.into();
                    tracing::info!("Fetch metadata OK | title={:?} | author={:?} | chapters={:?}",
                        remote_fic.title, remote_fic.author, remote_fic.chapters);

                    // Full metadata refresh — fix bad titles, stale counts, etc.
                    // Preserve local file tracking fields only.
                    let updated = Fanfic {
                    id: fic.id,
                    source: fic.source.clone(),
                    file_path: fic.file_path.clone(),
                    file_hash: fic.file_hash.clone(),
                    last_checked: Some(now.clone()),
                    // Everything else comes from the fresh API response
                    title: remote_fic.title,
                    author: remote_fic.author,
                    author_local_id: remote_fic.author_local_id,
                    author_url: remote_fic.author_url,
                    fichub_id: remote_fic.fichub_id,
                    chapters: remote_fic.chapters,
                    words: remote_fic.words,
                    status: remote_fic.status,
                    description: remote_fic.description,
                    rated: remote_fic.rated,
                    language: remote_fic.language,
                    genre: remote_fic.genre,
                    characters: remote_fic.characters,
                    reviews: remote_fic.reviews,
                    favs: remote_fic.favs,
                    follows: remote_fic.follows,
                    created: remote_fic.created,
                    fic_last_updated: remote_fic.fic_last_updated.clone(),
                    db_last_updated: Some(now.clone()),
                    remote_fic_last_updated: remote_fic.fic_last_updated,
                    remote_chapters: remote_fic.remote_chapters,
                    remote_file_hash: remote_fic.remote_file_hash,
                    download_urls: remote_fic.download_urls,
                };
                    let _ = db.insert_or_update_fanfic(&updated);
                }
                Err(fichub_core::api::FicHubError::Api(api_err)) => {
                    if api_err.err == -429 {
                        let seconds = api_err.retry_after.unwrap_or(3600);
                        let payload = serde_json::json!({ "seconds": seconds });
                        let _ = app.emit("api_throttled", &payload);
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.emit("api_throttled", &payload);
                        }
                        tracing::info!("Emitted api_throttled event (global + local to main)");
                    }
                    tracing::error!("API Error during fetch updates: {} (err: {})", api_err.msg, api_err.err);
                    break;
                }
                Err(e) => {
                    tracing::warn!("fetch_updates: API call failed for {:?}", fic.title);
                }
            }
        }
    }
    let _ = app.emit("db-changed", ());
    Ok(())
}

#[tauri::command]
async fn pull_updates(app: tauri::AppHandle, ids: Vec<i32>, force: bool, force_completed: bool) -> Result<(), String> {
    let client = fichub_core::api::FicHubClient::new(None);
    let db_path = get_db_path().ok_or("Library path not configured")?;
    let db = Db::new(db_path).map_err(|e| e.to_string())?;
    let config = config::AppConfig::load();
    let library_root = config.library_path.clone().unwrap_or_else(|| ".".to_string());

    let all_fics = db.get_all_fanfics().unwrap_or_default();
    let target_fics: Vec<Fanfic> = all_fics.into_iter()
        .filter(|f| ids.contains(&f.id.unwrap_or(-1)))
        .collect();

    for fic in target_fics {
        // Skip fics that are already complete — their content won't change
        if !force_completed && (
            fic.status.as_deref().map(|s| s.to_lowercase()).as_deref() == Some("complete") ||
            fic.status.as_deref().map(|s| s.to_lowercase()).as_deref() == Some("completed")
        ) {
            tracing::debug!("Skipping pull for completed fic: {:?}", fic.title);
            continue;
        }
        if !force && fichub_metadata::db::is_checked_today(&fic.last_checked) {
            continue;
        }
        if let Some(source) = &fic.source {
            match client.get_fic_metadata(source).await {
                Ok(response) => {
                    if let Some(ref urls) = response.urls {
                        if let Some(epub_url) = &urls.epub {
                            let mut remote_fic: Fanfic = response.clone().into();
                            let rel_path = fichub_core::config::construct_filename(&remote_fic, &config.filename_format);
                            let final_path = std::path::PathBuf::from(&library_root).join(rel_path);

                            if let Some(parent) = final_path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }

                            match client.download_file(&epub_url, &final_path).await {
                                Ok(_) => {
                                    remote_fic.file_path = Some(final_path.to_string_lossy().to_string());
                                    remote_fic.file_hash = remote_fic.remote_file_hash.clone();
                                    remote_fic.remote_fic_last_updated = None;
                                    remote_fic.remote_chapters = None;
                                    remote_fic.remote_file_hash = None;
                                    remote_fic.last_checked = Some(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
                                    let _ = db.insert_or_update_fanfic(&remote_fic);
                                }
                                Err(fichub_core::api::FicHubError::Api(api_err)) => {
                                    if api_err.err == -429 {
                                        let seconds = api_err.retry_after.unwrap_or(3600);
                                        let payload = serde_json::json!({ "seconds": seconds });
                                        let _ = app.emit("api_throttled", &payload);
                                        if let Some(window) = app.get_webview_window("main") {
                                            let _ = window.emit("api_throttled", &payload);
                                        }
                                        tracing::info!("Emitted api_throttled event (global + local to main)");
                                    }
                                    tracing::error!("API Error during pull download: {} (err: {})", api_err.msg, api_err.err);
                                    break;
                                }
                                Err(e) => {
                                    tracing::error!("Download failed for {}: {:?}", epub_url, e);
                                }
                            }
                        }
                    }
                }
                Err(fichub_core::api::FicHubError::Api(api_err)) => {
                    if api_err.err == -429 {
                        let seconds = api_err.retry_after.unwrap_or(3600);
                        let payload = serde_json::json!({ "seconds": seconds });
                        let _ = app.emit("api_throttled", &payload);
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.emit("api_throttled", &payload);
                        }
                        tracing::info!("Emitted api_throttled event (global + local to main)");
                    }
                    tracing::error!("API Error during pull metadata: {} (err: {})", api_err.msg, api_err.err);
                    break;
                }
                Err(e) => {
                    tracing::warn!("pull_updates: API call failed for {:?}", fic.title);
                }
            }
        }
    }
    let _ = app.emit("db-changed", ());
    Ok(())
}

#[derive(serde::Serialize)]
struct FileEntry {
    name: String,
    is_dir: bool,
    size_bytes: u64,
    modified: i64,
}

#[tauri::command]
fn read_directory(path: String) -> Result<Vec<FileEntry>, String> {
    tracing::info!("Reading directory: {}", path);
    let mut entries = Vec::new();
    match std::fs::read_dir(&path) {
        Ok(dir) => {
            for entry in dir.filter_map(Result::ok) {
                let metadata = entry.metadata().ok();
                let is_dir = metadata.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let size_bytes = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
                let modified = metadata.as_ref()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);

                entries.push(FileEntry {
                    name: entry.file_name().to_string_lossy().to_string(),
                    is_dir,
                    size_bytes,
                    modified
                });
            }

            entries.sort_by(|a, b| {
                b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name))
            });
            Ok(entries)
        }
        Err(e) => {
            Err(format!("Failed to access '{}': {}", path, e))
        }
    }
}

#[tauri::command]
async fn reindex_library(app: tauri::AppHandle, path: String, legacy_db: Option<String>) -> Result<i32, String> {
    tracing::info!("Starting recursive reindex of: {}", path);
    let db_path = get_db_path().ok_or("Library path not configured")?;
    let db = Db::new(db_path).map_err(|e| e.to_string())?;
    let client = fichub_core::api::FicHubClient::new(None);

    // Pass 1: Quick count of EPUBs for progress bar
    let mut total_files = 0;
    for entry in walkdir::WalkDir::new(&path).into_iter().filter_map(|e| e.ok()) {
        if entry.path().extension().unwrap_or_default() == "epub" {
            total_files += 1;
        }
    }
    tracing::info!("Found {} EPUB files to process.", total_files);

    let mut count = 0;
    let mut current_idx = 0;

    // Pass 2: Actual processing
    for entry in walkdir::WalkDir::new(&path).into_iter().filter_map(|e| e.ok()) {
        let p = entry.path();
        if p.file_name().map(|n| n == "fichub_custodian.sqlite").unwrap_or(false) {
            continue;
        }

        if p.extension().unwrap_or_default() == "epub" {
            tracing::debug!("Found EPUB: {:?}", p.file_name());

            if let Some(mut local_fic) = fichub_metadata::parser::parse_epub(p) {
                let source = local_fic.source.clone();
                let local_hash = fichub_metadata::parser::calculate_file_md5(p);
                local_fic.file_path = Some(p.to_string_lossy().to_string());
                local_fic.file_hash = local_hash.clone();

                let existing = match &source {
                    Some(src) => db.get_fanfic_by_source(src).map_err(|e| e.to_string()),
                    None => Ok(None),
                };

                match existing {
                    Ok(Some(mut existing_fic)) => {
                        tracing::info!("Updating entry: {} ({:?})",
                            existing_fic.title.as_deref().unwrap_or("Unknown"),
                            p.file_name().unwrap_or_default()
                        );
                        existing_fic.file_path = Some(p.to_string_lossy().to_string());
                        existing_fic.file_hash = local_hash;
                        let _ = db.insert_or_update_fanfic(&existing_fic);
                        count += 1;
                    }
                    Ok(None) => {
                        tracing::info!("New file discovered: {} ({:?})",
                            local_fic.title.as_deref().unwrap_or("Unknown"),
                            p.file_name().unwrap_or_default()
                        );
                        let mut final_fic = local_fic.clone();
                        let mut found_metadata = false;

                        if let Some(ldb_path) = &legacy_db {
                            tracing::debug!("Checking legacy database for metadata...");
                            let legacy_path = std::path::Path::new(ldb_path);
                            if let Ok(Some(legacy_fic)) = fichub_metadata::db::resolve_from_legacy_db(legacy_path, &source, &local_fic.title, &local_fic.author) {
                                tracing::info!("Metadata recovered from legacy database");
                                final_fic = legacy_fic;
                                final_fic.file_path = local_fic.file_path.clone();
                                final_fic.file_hash = local_fic.file_hash.clone();
                                found_metadata = true;
                            }
                        }

                        if !found_metadata {
                            if let Some(src) = &source {
                                tracing::info!("Fetching fresh metadata from FicHub API for: {}", src);
                                match client.get_fic_metadata(src).await {
                                    Ok(response) => {
                                        let api_fic: Fanfic = response.into();
                                        tracing::info!("API fetch OK | title={:?} | author={:?} | chapters={:?}",
                                            api_fic.title, api_fic.author, api_fic.chapters);
                                        final_fic = api_fic.clone();
                                        final_fic.file_path = local_fic.file_path.clone();
                                        final_fic.file_hash = local_fic.file_hash.clone();

                                        if local_fic.chapters != api_fic.chapters || local_hash != api_fic.remote_file_hash {
                                            final_fic.remote_chapters = api_fic.chapters;
                                            final_fic.remote_fic_last_updated = api_fic.fic_last_updated;
                                            final_fic.remote_file_hash = api_fic.remote_file_hash;
                                        }
                                        final_fic.last_checked = Some(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
                                    }
                                    Err(fichub_core::api::FicHubError::Api(api_err)) => {
                                        if api_err.err == -429 {
                                            let seconds = api_err.retry_after.unwrap_or(3600);
                                            let payload = serde_json::json!({ "seconds": seconds });
                                            let _ = app.emit("api_throttled", &payload);
                                            if let Some(window) = app.get_webview_window("main") {
                                                let _ = window.emit("api_throttled", &payload);
                                            }
                                            tracing::info!("Emitted api_throttled event (global + local to main)");
                                        }
                                        tracing::error!("API Error during reindex: {} (err: {})", api_err.msg, api_err.err);
                                        break; // Stop reindexing if throttled
                                    }
                                    Err(e) => {
                                        tracing::warn!("Failed to fetch metadata from API: {:?}", e);
                                    }
                                }
                            }
                        }

                        if db.insert_or_update_fanfic(&final_fic).is_ok() {
                            count += 1;
                        }
                    }
                    Err(e) => {
                        tracing::error!("DB lookup error for source {:?}: {}", source, e);
                    }
                }
            } else {
                tracing::warn!("Failed to parse EPUB: {:?}", p.file_name());
            }
            current_idx += 1;
            let _ = app.emit("reindex-progress", serde_json::json!({
                "current": current_idx,
                "total": total_files,
                "title": p.file_name().and_then(|n| n.to_str()).unwrap_or("Unknown")
            }));
        }
    }
    tracing::info!("Reindex complete. Total files processed: {}", count);
    let _ = app.emit("db-changed", ());
    Ok(count)
}

#[tauri::command]
async fn delete_fics(app: tauri::AppHandle, ids: Vec<i32>, metadata_too: bool) -> Result<(), String> {
    let db_path = get_db_path().ok_or("Library path not configured")?;
    let db = Db::new(db_path).map_err(|e| e.to_string())?;

    let all_fics = db.get_all_fanfics().unwrap_or_default();
    let target_fics: Vec<_> = all_fics.into_iter().filter(|f| ids.contains(&f.id.unwrap_or(-1))).collect();

    for fic in target_fics {
        if let Some(file_path) = &fic.file_path {
            let _ = std::fs::remove_file(file_path);
        }

        if let Some(id) = fic.id {
            if metadata_too {
                let _ = db.delete_fanfic(id);
            } else {
                let _ = db.remove_file_path(id);
            }
        }
    }

    let _ = app.emit("db-changed", ());
    Ok(())
}

#[tauri::command]
async fn open_file_dialog() -> Result<Option<String>, String> {
    let file = rfd::AsyncFileDialog::new()
        .add_filter("SQLite", &["sqlite", "db"])
        .pick_file()
        .await;

    Ok(file.map(|f| f.path().to_string_lossy().to_string()))
}

#[tauri::command]
async fn open_folder_dialog() -> Result<Option<String>, String> {
    let folder = rfd::AsyncFileDialog::new()
        .pick_folder()
        .await;

    Ok(folder.map(|f| f.path().to_string_lossy().to_string()))
}

#[tauri::command]
async fn get_debug_logs() -> Vec<String> {
    logger::get_logs()
}

#[tauri::command]
async fn export_debug_logs() -> Result<String, String> {
    if let Some(path) = rfd::AsyncFileDialog::new()
        .set_file_name("custodian_debug.log")
        .add_filter("Log file", &["log", "txt"])
        .save_file()
        .await {
            let log_content = logger::get_logs().join("\n");
            std::fs::write(path.path(), log_content).map_err(|e| e.to_string())?;
            Ok("Logs exported successfully".to_string())
    } else {
        Err("Export cancelled".to_string())
    }
}

pub fn launch() {
    tauri::Builder::default()
        .setup(|app| {
            logger::init(Some(app.handle().clone()));
            Ok(())
        })
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            get_all_fanfics,
            get_groups,
            get_fics_by_group,
            read_directory,
            download_fics,
            fetch_updates,
            pull_updates,
            reindex_library,
            delete_fics,
            open_file_dialog,
            open_folder_dialog,
            get_debug_logs,
            export_debug_logs
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
