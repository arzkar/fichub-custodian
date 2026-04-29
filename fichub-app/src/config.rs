use serde::{Deserialize, Serialize};
use fichub_metadata::models::Fanfic;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppConfig {
    pub library_path: Option<String>,
    #[serde(default = "default_filename_format")]
    pub filename_format: String,
    pub api_key: Option<String>,
    #[serde(default = "default_formats")]
    pub default_formats: Vec<String>,
    #[serde(default = "default_visible_columns")]
    pub visible_columns: Vec<String>,
}

fn default_filename_format() -> String {
    "[fandom]/[author]/[title]".to_string()
}

fn default_formats() -> Vec<String> {
    vec!["epub".to_string()]
}

fn default_visible_columns() -> Vec<String> {
    vec![
        "title".to_string(),
        "author".to_string(),
        "genre".to_string(),
        "chapters".to_string(),
        "words".to_string(),
        "status".to_string(),
    ]
}

impl AppConfig {
    pub fn load() -> Self {
        let new_dirs = directories::ProjectDirs::from("", "", "fichub-custodian");
        let old_dirs = directories::ProjectDirs::from("", "", "fichub_cli");

        if let Some(new_proj) = new_dirs {
            let new_path = new_proj.config_dir().join("config.json");
            
            // If new config doesn't exist, try to migrate from old
            if !new_path.exists() {
                if let Some(old_proj) = old_dirs {
                    let old_path = old_proj.data_dir().join("config.json");
                    if old_path.exists() {
                        tracing::info!("Migrating existing configuration from {:?} to {:?}", old_path, new_path);
                        let _ = std::fs::create_dir_all(new_proj.config_dir());
                        if let Ok(_) = std::fs::copy(&old_path, &new_path) {
                            tracing::info!("Migration successful.");
                        }
                    }
                }
            }

            // Load from new path
            if let Ok(content) = std::fs::read_to_string(&new_path) {
                if let Ok(config) = serde_json::from_str::<AppConfig>(&content) {
                    tracing::info!("Loaded library path from config: {:?}", config.library_path);
                    return config;
                }
            }
        }

        AppConfig { 
            library_path: None, 
            filename_format: default_filename_format(),
            api_key: None,
            default_formats: default_formats(),
            visible_columns: default_visible_columns(),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        if let Some(proj_dirs) = directories::ProjectDirs::from("", "", "fichub-custodian") {
            let config_path = proj_dirs.config_dir().join("config.json");
            let _ = std::fs::create_dir_all(proj_dirs.config_dir());
            let encoded = serde_json::to_string_pretty(self).unwrap();
            std::fs::write(&config_path, encoded).map_err(|e| e.to_string())?;
            Ok(())
        } else {
            Err("Could not find configuration dir".to_string())
        }
    }
}

pub fn construct_filename(fic: &Fanfic, format_string: &str) -> String {
    fichub_core::config::construct_filename(fic, format_string)
}
