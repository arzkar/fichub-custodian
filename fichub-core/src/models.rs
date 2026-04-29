use serde::{Deserialize, Serialize};
use fichub_metadata::models::{Fanfic, FanficUrl};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FicHubErrorResponse {
    pub err: i32,
    pub msg: String,
    pub retry_after: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FicHubResponse {
    pub meta: FicHubMeta,
    #[serde(default)]
    pub urls: Option<FicHubUrls>,
    #[serde(default)]
    pub hashes: Option<FicHubHashes>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FicHubMeta {
    pub id: String,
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
    pub updated: Option<String>,
    pub source: Option<String>,
    pub raw_extended_meta: Option<RawExtendedMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawExtendedMeta {
    pub fandom: Option<Vec<String>>,
    pub fandom_stubs: Option<Vec<String>>,
    pub favorites: Option<String>,
    pub follows: Option<String>,
    pub reviews: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FicHubUrls {
    pub epub: Option<String>,
    pub mobi: Option<String>,
    pub pdf: Option<String>,
    pub html: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FicHubHashes {
    pub epub: Option<String>,
    pub mobi: Option<String>,
    pub pdf: Option<String>,
    pub html: Option<String>,
}

impl Into<Fanfic> for FicHubResponse {
    fn into(self) -> Fanfic {
        let mut download_urls = Vec::new();
        if let Some(urls) = &self.urls {
            if let Some(url) = &urls.epub {
                download_urls.push(FanficUrl {
                    url_type: "epub".to_string(),
                    url: url.clone(),
                });
            }
            if let Some(url) = &urls.mobi {
                download_urls.push(FanficUrl {
                    url_type: "mobi".to_string(),
                    url: url.clone(),
                });
            }
            if let Some(url) = &urls.pdf {
                download_urls.push(FanficUrl {
                    url_type: "pdf".to_string(),
                    url: url.clone(),
                });
            }
            if let Some(url) = &urls.html {
                download_urls.push(FanficUrl {
                    url_type: "html".to_string(),
                    url: url.clone(),
                });
            }
        }

        let mut fanfic = Fanfic {
            id: None,
            fichub_id: Some(self.meta.id.clone()),
            title: self.meta.title.clone(),
            author: self.meta.author.clone(),
            author_local_id: self.meta.author_local_id.clone(),
            author_url: self.meta.author_url.clone(),
            chapters: self.meta.chapters,
            created: self.meta.created.clone(),
            description: self.meta.description.clone(),
            rated: self.meta.rated.clone(),
            language: self.meta.language.clone(),
            genre: self.meta.genre.clone(),
            characters: self.meta.characters.clone(),
            reviews: self.meta.reviews,
            favs: self.meta.favs,
            follows: self.meta.follows,
            status: self.meta.status.clone(),
            words: self.meta.words,
            fic_last_updated: self.meta.updated.clone(),
            db_last_updated: None,
            source: self.meta.source.clone(),
            file_path: None,
            file_hash: None,
            remote_fic_last_updated: None,
            remote_chapters: None,
            remote_file_hash: self.hashes.as_ref().and_then(|h| h.epub.clone()),
            last_checked: None,
            download_urls,
        };

        // Attempt to pull richer data from rawExtendedMeta if available
        if let Some(rem) = self.meta.raw_extended_meta {
            if fanfic.favs.is_none() {
                fanfic.favs = rem
                    .favorites
                    .and_then(|s| s.replace(",", "").parse().ok());
            }
            if fanfic.follows.is_none() {
                fanfic.follows = rem.follows.and_then(|s| s.replace(",", "").parse().ok());
            }
            if fanfic.reviews.is_none() {
                fanfic.reviews = rem.reviews.and_then(|s| s.replace(",", "").parse().ok());
            }
            if fanfic.genre.is_none() {
                fanfic.genre = rem
                    .fandom_stubs
                    .and_then(|f| f.first().cloned())
                    .or_else(|| rem.fandom.and_then(|f| f.first().cloned()));
            }
        }

        fanfic
    }
}
