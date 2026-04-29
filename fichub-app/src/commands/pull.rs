use crate::config;
use fichub_core::api::FicHubClient;
use fichub_metadata::db::Db;
use fichub_metadata::models::Fanfic;
use std::path::Path;

pub async fn run_pull(mut force: bool) -> Result<(), Box<dyn std::error::Error>> {
    tracing::info!("Pulling updates for stale fics...");
    let app_config = config::AppConfig::load();
    let library_root = app_config
        .library_path
        .clone()
        .unwrap_or_else(|| ".".to_string());
    let db_path = fichub_metadata::db::db_path_for_library(&library_root);
    let db = Db::new(&db_path).expect("Failed to initialize database");

    let fics = db.get_all_fanfics().unwrap_or_default();
    if fics.is_empty() {
        tracing::info!("No tracked fanfictions found.");
        return Ok(());
    }

    let mut skip_today = false;
    if !force {
        let today_count = fics
            .iter()
            .filter(|f| fichub_metadata::db::is_checked_today(&f.last_checked))
            .count();
        if today_count > 0 {
            tracing::info!(
                "! {} fics were already checked today. Skip them? [Y=Skip, n=Check anyway (Force), c=Cancel]",
                today_count
            );
            let mut input = String::new();
            std::io::stdin().read_line(&mut input).unwrap();
            match input.trim().to_lowercase().as_str() {
                "n" | "force" => force = true,
                "c" | "cancel" => return Ok(()),
                _ => skip_today = true,
            }
        }
    }

    let client = FicHubClient::new(None);
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut pull_count = 0;

    for mut fic in fics {
        if !force && skip_today && fichub_metadata::db::is_checked_today(&fic.last_checked) {
            continue;
        }

        if let Some(source) = &fic.source {
            // Optimization: If Fetch already identified it as stale and we have the URL saved
            let hash_stale_from_fetch =
                fic.remote_file_hash.is_some() && fic.remote_file_hash != fic.file_hash;
            let chapters_stale_from_fetch =
                fic.remote_chapters.is_some() && fic.remote_chapters != fic.chapters;
            let is_stale_from_fetch = hash_stale_from_fetch || chapters_stale_from_fetch;

            let saved_epub_url = fic
                .download_urls
                .iter()
                .find(|u| u.url_type == "epub")
                .map(|u| u.url.clone());

            if !force && is_stale_from_fetch && saved_epub_url.is_some() {
                let epub_url = saved_epub_url.unwrap();
                tracing::info!(
                    "==> Pulling update for {:?} (using saved URL)...",
                    fic.title.as_deref().unwrap_or("Unknown")
                );

                let file_path_str =
                    config::construct_filename(&fic, &app_config.filename_format);
                let final_path = Path::new(&library_root).join(&file_path_str);

                if let Some(parent) = final_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }

                if let Ok(_) = client.download_file(&epub_url, &final_path).await {
                    fic.chapters = fic.remote_chapters;
                    fic.fic_last_updated = fic.remote_fic_last_updated.clone();
                    fic.file_hash = fic.remote_file_hash.clone();
                    fic.file_path = Some(final_path.to_string_lossy().to_string());
                    fic.remote_chapters = None;
                    fic.remote_fic_last_updated = None;
                    fic.remote_file_hash = None;
                    fic.last_checked = Some(now.clone());

                    let _ = db.insert_or_update_fanfic(&fic);
                    pull_count += 1;
                    continue; // Skip the metadata API hit
                }
            }

            // Fallback to standard flow (hitting metadata API if not already skipped)
            tracing::info!("Checking: {:?}", fic.title.as_deref().unwrap_or("Unknown"));
            match client.get_fic_metadata(source).await {
                Ok(remote_metadata) => {
                    fic.last_checked = Some(now.clone());
                    let _ = db.insert_or_update_fanfic(&fic);

                    let remote_fic: Fanfic = remote_metadata.clone().into();
                    let hash_stale = remote_fic.remote_file_hash.is_some()
                        && remote_fic.remote_file_hash != fic.file_hash;
                    let is_stale = remote_fic.fic_last_updated != fic.fic_last_updated
                        || remote_fic.chapters != fic.chapters
                        || hash_stale;

                    if is_stale || force {
                        tracing::info!(
                            "==> UPDATE FOUND for {:?}!",
                            remote_fic.title.as_deref().unwrap_or("Unknown")
                        );
                        if let Some(urls) = remote_metadata.clone().urls {
                            if let Some(epub_url) = urls.epub {
                                let file_path_str = config::construct_filename(
                                    &remote_fic,
                                    &app_config.filename_format,
                                );
                                let final_path = Path::new(&library_root).join(&file_path_str);

                                if let Some(parent) = final_path.parent() {
                                    let _ = std::fs::create_dir_all(parent);
                                }

                                tracing::info!("Downloading file update: {}", final_path.display());
                                if let Ok(_) = client.download_file(&epub_url, &final_path).await {
                                    let mut updated_fic: Fanfic = remote_metadata.into();
                                    updated_fic.file_path = Some(final_path.to_string_lossy().to_string());
                                    updated_fic.file_hash = updated_fic.remote_file_hash.clone();
                                    updated_fic.remote_file_hash = None;
                                    updated_fic.remote_chapters = None;
                                    updated_fic.remote_fic_last_updated = None;
                                    updated_fic.last_checked = Some(now.clone());
                                    let _ = db.insert_or_update_fanfic(&updated_fic);
                                    pull_count += 1;
                                }
                            }
                        }
                    }
                }
                Err(e) => tracing::error!("Failed to check URL '{}' - {}", source, e),
            }
        }
    }
    tracing::info!("Pull complete. Updated {} fics.", pull_count);

    Ok(())
}
