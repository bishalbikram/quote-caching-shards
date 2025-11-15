use std::time;

pub mod logging;
pub mod pricing;

pub use logging::setup_logging;

pub fn float_to_fixed(val: f64, scale: u64) -> u64 {
    (val * scale as f64).round() as u64
}

pub fn get_current_time() -> anyhow::Result<u64> {
    Ok(time::SystemTime::now()
        .duration_since(time::UNIX_EPOCH)?
        .as_secs())
}
