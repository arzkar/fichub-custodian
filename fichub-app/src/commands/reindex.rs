use fichub_core::api::FicHubClient;
use fichub_metadata::db::Db;
use fichub_metadata::models::Fanfic;
use std::path::Path;
use walkdir::WalkDir;

pub async fn run_reindex(
    folder: String,
    legacy_db: Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    tracing::info!("Syncing database with directory: {}", folder);
    if let Some(ldb) = &legacy_db {
        tracing::info!("Using legacy database for migration: {}", ldb);
    }
    let db_path = fichub_metadata::db::db_path_for_library(&folder);
    let db = Db::new(&db_path).expect("Failed to initialize database");
    let client = FicHubClient::new(None);
    let mut updated = 0;
    let mut imported = 0;
    let mut failed = 0;

    for entry in WalkDir::new(&folder).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();
        if path
            .file_name()
            .map(|n| n == "fichub_custodian.sqlite")
            .unwrap_or(false)
        {
            continue;
        }
        if path.extension().unwrap_or_default() == "epub" {
            if let Some(mut local_fic) = fichub_metadata::parser::parse_epub(path) {
                let source = local_fic.source.clone();
                let local_hash = fichub_metadata::parser::calculate_file_md5(path);
                local_fic.file_path = Some(path.to_string_lossy().to_string());
                local_fic.file_hash = local_hash.clone();

                let existing = match &source {
                    Some(src) => db.get_fanfic_by_source(src).map_err(|e| e.to_string()),
                    None => Ok(None),
                };

                match existing {
                    Ok(Some(mut existing_fic)) => {
                        // UPDATE EXISTING (Local only)
                        existing_fic.file_path = Some(path.to_string_lossy().to_string());
                        existing_fic.file_hash = local_hash;
                        if let Err(e) = db.insert_or_update_fanfic(&existing_fic) {
                            tracing::error!("  Failed to update path for {:?}: {}", existing_fic.title, e);
                        } else {
                            updated += 1;
                        }
                    }
                    Ok(None) => {
                        // IMPORT NEW
                        let mut final_fic = local_fic.clone();
                        let mut found_metadata = false;

                        // Try Legacy DB first if provided
                        if let Some(ldb_path) = &legacy_db {
                            let legacy_path = Path::new(ldb_path);
                            match fichub_metadata::db::resolve_from_legacy_db(
                                legacy_path,
                                &source,
                                &local_fic.title,
                                &local_fic.author,
                            ) {
                                Ok(Some(legacy_fic)) => {
                                    tracing::info!(
                                        "  Found in legacy DB: {:?}",
                                        legacy_fic.title.as_deref().unwrap_or("?")
                                    );
                                    // Merge legacy metadata into our local_fic (which has path/hash)
                                    final_fic = legacy_fic;
                                    final_fic.file_path = local_fic.file_path.clone();
                                    final_fic.file_hash = local_fic.file_hash.clone();
                                    found_metadata = true;
                                }
                                Ok(None) => {}
                                Err(e) => tracing::error!("  Legacy DB error: {}", e),
                            }
                        }

                        // Fallback to API if still minimal
                        if !found_metadata {
                            if let Some(src) = &source {
                                tracing::info!(
                                    "  New file! Fetching API metadata for: {:?}",
                                    local_fic.title.as_deref().unwrap_or("?")
                                );
                                match client.get_fic_metadata(src).await {
                                    Ok(response) => {
                                        let api_fic: Fanfic = response.into();
                                        final_fic = api_fic.clone();
                                        final_fic.file_path = local_fic.file_path.clone();
                                        final_fic.file_hash = local_fic.file_hash.clone();

                                        // Tracking remote state
                                        if local_fic.chapters != api_fic.chapters
                                            || local_hash != api_fic.remote_file_hash
                                        {
                                            final_fic.remote_chapters = api_fic.chapters;
                                            final_fic.remote_fic_last_updated =
                                                api_fic.fic_last_updated;
                                            final_fic.remote_file_hash = api_fic.remote_file_hash;
                                        }
                                        final_fic.last_checked = Some(
                                            chrono::Local::now()
                                                .format("%Y-%m-%d %H:%M:%S")
                                                .to_string(),
                                        );
                                        found_metadata = true;
                                    }
                                    Err(e) => tracing::error!("  API error for {:?}: {}", src, e),
                                }
                            }
                        }

                        // Save if we have any metadata (local, legacy, or api)
                        if let Err(e) = db.insert_or_update_fanfic(&final_fic) {
                            tracing::error!("  Failed to import {:?}: {}", final_fic.title, e);
                            failed += 1;
                        } else {
                            let import_source = if found_metadata {
                                if legacy_db.is_some() && !final_fic.fichub_id.is_none() {
                                    "Legacy DB"
                                } else {
                                    "API"
                                }
                            } else {
                                "Local Minimal"
                            };
                            tracing::info!(
                                "  Imported ({}) : {:?}",
                                import_source,
                                final_fic.title.as_deref().unwrap_or("Unknown")
                            );
                            imported += 1;
                        }
                    }
                    Err(e) => {
                        tracing::error!("  Database error: {}", e);
                        failed += 1;
                    }
                }
            }
        }
    }
    tracing::info!(
        "Sync complete! Updated: {}, Imported: {}, Failed: {}",
        updated, imported, failed
    );

    Ok(())
}
