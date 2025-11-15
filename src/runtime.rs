use once_cell::sync::Lazy;
use rayon::{ThreadPool, ThreadPoolBuilder};
use tracing::info;

pub static RAYON_POOL: Lazy<ThreadPool> = Lazy::new(|| {
    let num_cpus = std::thread::available_parallelism().unwrap().get();
    info!("number of cpus: {num_cpus}");

    ThreadPoolBuilder::new()
        .thread_name(|_| "rayon runtime pool".to_string())
        .num_threads(8)
        .build()
        .expect("Failed to build rayon runtime pool")
});
