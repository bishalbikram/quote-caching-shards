use std::sync::Arc;

use anyhow::{Context, Result};
use async_nats::jetstream;
use tracing::{info, instrument};

use crate::{
    config::{AppConfig, ConsumerConfig, StreamConfig},
    types::simulation::SimulationData,
};

#[derive(Clone)]
pub struct NatsClient {
    pub jetstream: jetstream::Context,
    config: Arc<AppConfig>,
}

impl NatsClient {
    #[instrument(skip(config))]
    pub async fn connect(config: Arc<AppConfig>) -> Result<Self> {
        let client = async_nats::connect(&config.nats_url)
            .await
            .context("Failed to connect to NATS server")?;

        let jetstream = jetstream::new(client.clone());

        info!("Connected to NATS server at {}", config.nats_url);

        Ok(Self { jetstream, config })
    }

    #[instrument(skip(self, stream_config))]
    pub async fn create_or_get_stream(
        &self,
        stream_config: StreamConfig,
    ) -> Result<jetstream::stream::Stream> {
        let mut config = jetstream::stream::Config {
            name: stream_config.name.clone(),
            subjects: stream_config.subjects.clone(),
            ..Default::default()
        };

        if let Some(max_size) = stream_config.max_message_size {
            config.max_message_size = max_size;
        }

        let stream = self
            .jetstream
            .get_or_create_stream(config)
            .await
            .context(format!("Failed to create stream: {}", stream_config.name))?;

        info!("Stream '{}' ready", stream_config.name);

        Ok(stream)
    }

    #[instrument(skip(self, stream, consumer_config))]
    pub async fn create_or_get_consumer(
        &self,
        stream: &jetstream::stream::Stream,
        consumer_config: ConsumerConfig,
    ) -> Result<jetstream::consumer::Consumer<jetstream::consumer::pull::Config>> {
        let config = jetstream::consumer::pull::Config {
            name: consumer_config.name,
            durable_name: consumer_config.durable_name,
            filter_subjects: consumer_config.filter_subjects,
            ..Default::default()
        };

        let consumer = stream
            .get_or_create_consumer("consumer", config)
            .await
            .context("Failed to create consumer")?;

        info!("Consumer created");

        Ok(consumer)
    }

    pub async fn publish_simulation_data(
        &self,
        data: &SimulationData,
    ) -> Result<(), anyhow::Error> {
        let payload = serde_json::to_vec(data)
            .map_err(|e| anyhow::anyhow!("Failed to serialize curve: {}", e))?;

        let subject = format!(
            "{}.{}_{}",
            self.config.simulation_data_subject_pattern.clone(),
            data.token_0,
            data.token_1
        );

        self.jetstream
            .publish(subject.clone(), payload.into())
            .await
            .map_err(|e| anyhow::anyhow!("Failed to publish to NATS: {}", e))?;

        info!(
            "Published simulation data for {} -> {} to NATS subject {}",
            data.token_0, data.token_1, subject
        );

        Ok(())
    }
}
