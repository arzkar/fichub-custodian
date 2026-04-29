use crate::config;
use fichub_core::api::FicHubClient;
use fichub_metadata::db::Db;
use fichub_metadata::models::Fanfic;

pub async fn run_fetch(mut force: bool) -> Result<(), Box<dyn std::error::Error>> {
    tracing::info!("Syncing metadata for tracked fics...");
    let app_config = config::AppConfig::load();
    let library_root = app_config.library_path.clone().unwrap_or_else(|| ".".to_string());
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

    for mut fic in fics {
        if !force && skip_today && fichub_metadata::db::is_checked_today(&fic.last_checked) {
            continue;
        }

        if let Some(source) = &fic.source {
            tracing::info!("Fetching: {:?}", fic.title.as_deref().unwrap_or("Unknown"));
            if let Ok(response) = client.get_fic_metadata(source).await {
                let remote_fic: Fanfic = response.into();
                fic.remote_fic_last_updated = remote_fic.fic_last_updated;
                fic.remote_chapters = remote_fic.chapters;
                fic.remote_file_hash = remote_fic.remote_file_hash;
                fic.last_checked = Some(now.clone());
                let _ = db.insert_or_update_fanfic(&fic);
            }
        }
    }
    tracing::info!("Fetch complete.");

    Ok(())
}
