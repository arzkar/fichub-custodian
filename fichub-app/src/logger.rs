use std::sync::{Arc, Mutex};
use directories::ProjectDirs;
use std::path::PathBuf;
use tracing_subscriber::prelude::*;
use tracing_subscriber::{fmt, Registry};
use once_cell::sync::Lazy;
use tauri::AppHandle;
use tauri::Emitter;

pub static APP_HANDLE: Lazy<Arc<Mutex<Option<AppHandle>>>> = Lazy::new(|| {
    Arc::new(Mutex::new(None))
});

pub struct TauriLayer;

impl<S> tracing_subscriber::Layer<S> for TauriLayer
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut visitor = LogVisitor::new();
        event.record(&mut visitor);
        
        let level = *event.metadata().level();
        let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let message = format!("[{}] {}: {}", timestamp, level, visitor.message);

        // Emit to Tauri if handle is available
        if let Ok(handle_lock) = APP_HANDLE.lock() {
            if let Some(handle) = handle_lock.as_ref() {
                let _ = handle.emit("debug-log", serde_json::json!({ "message": message }));
            }
        }
    }
}

struct LogVisitor {
    message: String,
}

impl LogVisitor {
    fn new() -> Self {
        Self { message: String::new() }
    }
}

impl tracing::field::Visit for LogVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{:?}", value);
        }
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_string();
        }
    }
}

pub fn init(app_handle: Option<AppHandle>) {
    // 1. Setup persistent file logging
    let dir = directories::ProjectDirs::from("", "", "fichub-custodian")
        .map(|p| p.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    
    let _ = std::fs::create_dir_all(&dir);
    let file_appender = tracing_appender::rolling::daily(&dir, "custodian.log");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);

    // Filter noise: INFO for all, DEBUG for our own crates
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(
            "info,fichub_custodian=debug,fichub_metadata=debug,fichub_core=debug"
        ));

    // Store app handle for events
    if let Ok(mut handle_lock) = APP_HANDLE.lock() {
        *handle_lock = app_handle;
    }

    // 2. Combine layers
    let subscriber = Registry::default()
        .with(filter)
        .with(fmt::layer().with_writer(std::io::stdout).with_ansi(true))
        .with(fmt::layer().with_writer(non_blocking).with_ansi(false))
        .with(TauriLayer);

    Box::leak(Box::new(_guard));

    tracing::subscriber::set_global_default(subscriber).expect("Failed to set subscriber");
    
    tracing::info!("Deep logging system initialized at {:?}", dir);
}

pub fn get_logs() -> Vec<String> {
    vec!["Live streaming enabled. No history buffer maintained to reduce overhead.".to_string()]
}

pub fn get_log_file_path() -> Option<PathBuf> {
    ProjectDirs::from("", "", "fichub-custodian")
        .map(|p| p.data_dir().join("custodian.log"))
}
