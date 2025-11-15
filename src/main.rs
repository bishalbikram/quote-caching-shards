mod api;
mod app;
mod config;
mod error;
mod graph;
mod message_processor;
// mod messaging;
mod nats_client;
mod pool;
mod runtime;
mod services;
mod simulate;
mod system_data;
mod tokens;
mod types;
mod utils;

use crate::{app::QuoteCachingApp, config::AppConfig};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize logging
    let _guard = crate::utils::setup_logging()?;

    // Load configuration
    let config = AppConfig::default();

    // Create and run the application
    let app = QuoteCachingApp::new(config);
    app.run().await
}
