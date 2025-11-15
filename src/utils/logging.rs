//! Logging setup and configuration

use anyhow::Result;
use tracing_appender::{self, non_blocking::WorkerGuard, rolling};
use tracing_subscriber::{
    self, filter::LevelFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt,
};

pub fn setup_logging() -> Result<WorkerGuard> {
    // Create a daily rolling file appender
    let file_appender = rolling::daily("output/logs", "rust_caching_logs");

    // Wrap in non-blocking mode (so logging doesn't block your program)
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    // Build the subscriber
    tracing_subscriber::registry()
        // console logging layer
        .with(
            fmt::layer()
                .with_target(false)
                .with_thread_ids(false)
                .with_ansi(true)
                .with_level(true),
        )
        // file logging layer
        .with(
            fmt::layer()
                .with_writer(non_blocking)
                .with_target(true)
                .with_thread_ids(false)
                .with_level(true)
                .with_ansi(false),
        )
        // filter layer
        .with(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive(LevelFilter::INFO.into()),
        )
        .init();

    return Ok(guard);
}
