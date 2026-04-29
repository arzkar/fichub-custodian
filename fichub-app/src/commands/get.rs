use crate::config;
use fichub_core::api::FicHubClient;
use fichub_metadata::db::Db;
use std::path::PathBuf;

pub async fn run_get(
    url: Option<String>,
    infile: Option<String>,
    list_url: Option<String>,
    out_dir: Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    tracing::info!("Initializing Get engine...");
    let app_config = config::AppConfig::load();
    let library_root = app_config.library_path.clone().unwrap_or_else(|| ".".to_string());
    let db_path = fichub_metadata::db::db_path_for_library(&library_root);
    let db = Db::new(&db_path).ok();
    let client = FicHubClient::new(None);

    let mut urls_to_fetch = Vec::new();

    if let Some(u) = url {
        urls_to_fetch.push(u);
    }
    if let Some(file_path) = infile {
        if let Ok(content) = std::fs::read_to_string(&file_path) {
            urls_to_fetch.extend(
                content
                    .lines()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty()),
            );
        } else {
            tracing::error!("Failed to read urls from file: {}", file_path);
        }
    }
    if let Some(urls) = list_url {
        urls_to_fetch.extend(
            urls.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
        );
    }

    if urls_to_fetch.is_empty() {
        tracing::error!("No URLs provided. Use --url, --infile, or --list-url.");
    }

    for u in urls_to_fetch {
        tracing::info!("Fetching metadata for: {}", u);
        match client.get_fic_metadata(&u).await {
            Ok(response) => {
                let fic: fichub_metadata::models::Fanfic = response.clone().into();
                tracing::info!(
                    "Successfully fetched: {:?}",
                    fic.title.as_deref().unwrap_or("Unknown")
                );

                if let Some(local_db) = &db {
                    if let Err(e) = local_db.insert_or_update_fanfic(&fic) {
                        tracing::error!("Failed to record fetch to database: {}", e);
                    }
                }

                if let Some(urls) = response.clone().urls {
                    if let Some(epub_url) = urls.epub {
                        let file_path_str =
                            config::construct_filename(&fic, &app_config.filename_format);

                        let mut out_path_buf = PathBuf::from(".");
                        if let Some(dir) = &out_dir {
                            out_path_buf = PathBuf::from(dir);
                        }
                        let final_path = out_path_buf.join(&file_path_str);

                        if let Some(parent) = final_path.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }

                        tracing::info!("Downloading file: {}", final_path.display());
                        if let Err(err) = client.download_file(&epub_url, &final_path).await {
                            tracing::error!("Network error while downloading: {}", err);
                        } else {
                            if let Some(local_db) = &db {
                                let mut updated_fic: fichub_metadata::models::Fanfic =
                                    response.into();
                                updated_fic.file_path = Some(final_path.to_string_lossy().to_string());
                                let _ = local_db.insert_or_update_fanfic(&updated_fic);
                            }
                        }
                    }
                }
            }
            Err(e) => {
                tracing::error!("Failed to retrieve data for {}: {}", u, e);
            }
        }
    }

    Ok(())
}
