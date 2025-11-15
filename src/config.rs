use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub nats_url: String,
    pub lq_snapshot_stream_name: String,
    pub lq_snapshot_consumer_name: String,
    pub lq_snapshot_subject_pattern: String,
    pub curve_stream_name: String,
    pub curve_consumer_name: String,
    pub curve_subject_pattern: String,
    pub curve_snapshot_stream_name: String,
    pub curve_snapshot_consumer_name: String,
    pub curve_snapshot_subject_pattern: String,
    pub oracle_stream_name: String,
    pub oracle_consumer_name: String,
    pub oracle_subject_pattern: String,
    pub private_liquidity_stream_name: String,
    pub private_liquidity_consumer_name: String,
    pub private_liquidity_subject_pattern: String,
    pub simulation_data_subject_pattern: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            nats_url: "nats://localhost:4222".to_string(),
            lq_snapshot_stream_name: "LQ_SNAPSHOT".to_string(),
            lq_snapshot_consumer_name: "LQ_SNAPSHOT_CONSUMER".to_string(),
            lq_snapshot_subject_pattern: "liquidity.pool.snapshot.>".to_string(),
            curve_stream_name: "EDGE_CURVE_DELTA".to_string(),
            curve_consumer_name: "EDGE_CURVE_CONSUMER".to_string(),
            curve_subject_pattern: "edge.curve.delta.>".to_string(),
            curve_snapshot_stream_name: "EDGE_CURVE".to_string(),
            curve_snapshot_consumer_name: "EDGE_CURVE_SNAPSHOT".to_string(),
            curve_snapshot_subject_pattern: "edge.curve.snapshot.>".to_string(),
            oracle_stream_name: "ORACLE_DELTA".to_string(),
            oracle_consumer_name: "ORACLE_DELTA_CONSUMER".to_string(),
            oracle_subject_pattern: "oracle.update.>".to_string(),
            private_liquidity_stream_name: "LQ_PRIVATE".to_string(),
            private_liquidity_consumer_name: "LQ_PRIVATE_CONSUMER".to_string(),
            private_liquidity_subject_pattern: "liquidity.private.>".to_string(),
            simulation_data_subject_pattern: "publisher.simulation".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamConfig {
    pub name: String,
    pub subjects: Vec<String>,
    pub max_message_size: Option<i32>,
}

impl StreamConfig {
    pub fn new(name: String, subjects: Vec<String>) -> Self {
        Self {
            name,
            subjects,
            max_message_size: Some(10_000),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumerConfig {
    pub name: Option<String>,
    pub durable_name: Option<String>,
    pub filter_subjects: Vec<String>,
}

impl ConsumerConfig {
    pub fn new_ephemeral(name: Option<String>, filter_subjects: Vec<String>) -> Self {
        Self {
            name,
            durable_name: None,
            filter_subjects,
        }
    }

    pub fn new_durable(durable_name: String, filter_subjects: Vec<String>) -> Self {
        Self {
            name: None,
            durable_name: Some(durable_name),
            filter_subjects,
        }
    }
}
