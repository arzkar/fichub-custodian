use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FanficUrl {
    pub url_type: String, // 'epub', 'mobi', etc.
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Fanfic {
    pub id: Option<i32>,
    pub fichub_id: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_local_id: Option<String>,
    pub author_url: Option<String>,
    pub chapters: Option<i32>,
    pub created: Option<String>,
    pub description: Option<String>,
    pub rated: Option<String>,
    pub language: Option<String>,
    pub genre: Option<String>,
    pub characters: Option<String>,
    pub reviews: Option<i32>,
    pub favs: Option<i32>,
    pub follows: Option<i32>,
    pub status: Option<String>,
    pub words: Option<i32>,
    pub fic_last_updated: Option<String>,
    pub db_last_updated: Option<String>,
    pub source: Option<String>,
    pub file_path: Option<String>,
    pub file_hash: Option<String>,
    pub remote_fic_last_updated: Option<String>,
    pub remote_chapters: Option<i32>,
    pub remote_file_hash: Option<String>,
    pub last_checked: Option<String>,
    #[serde(default)]
    pub download_urls: Vec<FanficUrl>,
}
