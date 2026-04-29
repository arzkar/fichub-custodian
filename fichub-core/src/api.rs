use reqwest::Client;
use std::time::Duration;
use std::path::Path;
use crate::models::{FicHubResponse, FicHubErrorResponse};

#[derive(Debug, serde::Serialize)]
pub enum FicHubError {
    Request(String),
    Api(FicHubErrorResponse),
}

impl From<reqwest::Error> for FicHubError {
    fn from(err: reqwest::Error) -> Self {
        FicHubError::Request(err.to_string())
    }
}

impl std::fmt::Display for FicHubError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FicHubError::Request(e) => write!(f, "Network error: {}", e),
            FicHubError::Api(api_err) => write!(f, "API error: {} (err: {})", api_err.msg, api_err.err),
        }
    }
}

pub struct FicHubClient {
    client: Client,
    api_key: Option<String>,
}

impl FicHubClient {
    pub fn new(api_key: Option<String>) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("FicHub-Custodian/0.1.0")
            .build()
            .unwrap();
            
        Self { client, api_key }
    }

    async fn enforce_rate_limit(&self) {
        let secs = rand::random_range(1..=10);
        tracing::debug!("FicHub API Rate Limit Guard: Sleeping for {}s...", secs);
        tokio::time::sleep(Duration::from_secs(secs)).await;
    }

    pub async fn get_fic_metadata(&self, url: &str) -> Result<FicHubResponse, FicHubError> {
        self.enforce_rate_limit().await;
        
        let mut request = self.client.get("https://fichub.net/api/v0/epub")
            .query(&[("q", url)]);
            
        if let Some(key) = &self.api_key {
            request = request.header("Authorization", format!("Bearer {}", key));
        }

        let response = request.send().await?;
        let status = response.status();
        
        if status == 429 {
            let err_res = response.json::<FicHubErrorResponse>().await?;
            return Err(FicHubError::Api(err_res));
        }
        
        let response_data = response.json::<FicHubResponse>().await?;
        Ok(response_data)
    }

    pub async fn download_file(&self, relative_url: &str, out_path: &Path) -> Result<(), FicHubError> {
        self.enforce_rate_limit().await;
        
        let full_url = format!("https://fichub.net{}", relative_url);
        let mut request = self.client.get(&full_url);
        
        if let Some(key) = &self.api_key {
            request = request.header("Authorization", format!("Bearer {}", key));
        }

        let response = request.send().await?;
        let status = response.status();
        
        if status == 429 {
            let err_res = response.json::<FicHubErrorResponse>().await?;
            return Err(FicHubError::Api(err_res));
        }

        let response_bytes = response.bytes().await?;
        if let Err(e) = std::fs::write(out_path, response_bytes) {
            eprintln!("Failed to write the physical file to disk: {}", e);
        }
        Ok(())
    }
}
