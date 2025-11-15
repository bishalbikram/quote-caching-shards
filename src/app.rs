use anyhow::Result;
use async_nats::jetstream;
use ethnum::U256;
use futures::StreamExt;
use tokio::task::JoinHandle;
use tracing::info;

use std::{collections::HashSet, sync::Arc, time::Duration};

use crate::{
    api::api_services::api_service::APIService,
    config::{AppConfig, ConsumerConfig, StreamConfig},
    graph::graph::GraphBuilder,
    message_processor::{
        CurveMessageHandler, CurveSnapshotMessageHandler, MessageProcessor, OracleMessageHandler,
        PrivateLiquidityMessageHandler, SnapshotMessageHandler,
    },
    nats_client::NatsClient,
    pool::PoolId,
    services::{quote_service::QuoteService, simulation_service::SimulationService},
    system_data::DeFiSystemData,
    tokens::token_management::WrappedAssetManagemet,
    types::curve::PoolCurve,
};

pub struct QuoteCachingApp {
    config: Arc<AppConfig>,
    system_data: Arc<DeFiSystemData>,
}

impl QuoteCachingApp {
    pub fn new(config: AppConfig) -> Self {
        Self {
            config: Arc::new(config),
            system_data: Arc::new(DeFiSystemData::new()),
        }
    }

    pub async fn run(self) -> Result<()> {
        info!("Starting Quote Caching");

        let (curve_update_tx, curve_update_rx) = tokio::sync::mpsc::channel(1000);

        let nats_client = Arc::new(NatsClient::connect(self.config.clone()).await?);
        let graph_builder = Arc::new(GraphBuilder::new(self.system_data.clone()));
        let quote_service = Arc::new(QuoteService::new(graph_builder.clone()));

        self.fetch_all_snapshots(&nats_client, &self.config)
            .await??;

        // self.fetch_all_curve_snapshots(&nats_client, &self.config)
        //     .await??;

        // Post-processing setup
        info!("Setting up wrapped tokens and pools...");
        WrappedAssetManagemet::new(self.system_data.clone()).setup_wrapped_tokens_and_pools();

        info!("Building and caching graph...");
        graph_builder.build_graph().unwrap();

        // Spawn background task for caching paths
        tokio::task::spawn_blocking(move || {
            graph_builder
                .cache_all_paths_between_hub_assets()
                .expect("Failed to cache all paths between hub assets");
        })
        .await?;

        let curve_task = self.spawn_curve_stream(&nats_client, curve_update_tx);
        let curve_snapshot_task = self.spawn_curve_snapshot_stream(&nats_client);
        let oracle_task = self.spawn_oracle_stream(&nats_client);
        let private_liquidity_task = self.spawn_private_liquidity_stream(&nats_client);
        let api_service = APIService::new(quote_service.clone()).start_service()?;
        let process_curve_update_task =
            self.process_curve_updates(curve_update_rx, quote_service.clone());

        info!("Total tokens: {}", self.system_data.tokens.len());
        info!("Total pools: {}", self.system_data.pools.len());
        info!("Setup complete! Other streams continue running in background...");

        // Keep other streams running - you can choose to wait for them or return
        let results = tokio::try_join!(
            curve_task,
            oracle_task,
            private_liquidity_task,
            api_service,
            process_curve_update_task,
            curve_snapshot_task
        );

        match results {
            Ok(_) => info!("All streams completed"),
            Err(e) => info!("One or more streams failed: {}", e),
        }

        Ok(())
    }

    fn process_curve_updates(
        &self,
        curve_update_rx: tokio::sync::mpsc::Receiver<PoolCurve>,
        quote_service: Arc<QuoteService>,
    ) -> JoinHandle<Result<()>> {
        let mut curve_update_rx = curve_update_rx;
        let system_data = self.system_data.clone();

        tokio::spawn(async move {
            loop {
                let mut curve_updates = Vec::new();

                // Unique paths to simulate a batch of curve updates
                let mut unique_paths_ids = HashSet::new();
                let mut unique_paths = Vec::new();

                // Unique quote pairs
                let mut unique_quote_pairs = Vec::new();

                loop {
                    tokio::select! {
                        Some(curve) = curve_update_rx.recv() => {
                            info!("Received curve update: {:?}", curve.pool_meta.pool_addr);

                            curve_updates.push(curve);

                            if curve_updates.len() >= 5 {
                                break;
                            }
                        }
                        _ = tokio::time::sleep(Duration::from_secs(5)) => {
                            info!("No curve updates received, sleeping for 1 second");

                            break;
                        }
                    }
                }

                info!("Processing {} curve updates", curve_updates.len());

                if !curve_updates.is_empty() {
                    for curve in curve_updates {
                        let pool_id = PoolId::new(
                            curve.pool_meta.token0_chain_id.clone(),
                            curve.pool_meta.pool_addr.clone(),
                        );

                        let pool = system_data.pools.get(&pool_id);
                        if let Some(pool) = pool {
                            let mut pool_curve = pool.curve.write();
                            pool_curve.curve_points_zero_to_one =
                                curve.curve_points_zero_to_one.clone();
                            pool_curve.curve_points_one_to_zero =
                                curve.curve_points_one_to_zero.clone();
                            pool_curve.generated_at = curve.generated_at;

                            info!("Updated curve for pool: {:?}", pool_id);

                            for path in pool.paths.read().iter() {
                                if !unique_paths_ids.contains(&path.path_id) {
                                    unique_paths.push(path.clone());
                                    unique_quote_pairs.push(path.quote_pair.clone());
                                }
                                unique_paths_ids.insert(path.path_id);
                            }
                        } else {
                            info!("Pool not found, skipping curve update: {:?}", pool_id);
                        }
                    }
                }

                // Simulate all the affected paths
                let simulation_service = SimulationService::new();
                simulation_service.simulate_all_paths(Arc::new(unique_paths))?;

                // Refresh the affected quote pairs
                for quote_pair in unique_quote_pairs {
                    info!(
                        "Refreshing quote pair token0: {:?}",
                        quote_pair.token0.metadata.token_addr
                    );
                    info!(
                        "Refreshing quote pair token1: {:?}",
                        quote_pair.token1.metadata.token_addr
                    );

                    let res = quote_service.get_quote_cached(
                        U256::from(100000000000000000_u128),
                        &quote_pair.token0,
                        &quote_pair.token1,
                    );

                    match res {
                        Ok(quote) => {
                            info!("Quote: {:?}", quote);
                        }
                        Err(e) => {
                            info!("Error getting quote: {:?}", e);
                        }
                    }
                }
            }
        })
    }

    fn fetch_all_snapshots(
        &self,
        nats_client: &NatsClient,
        config: &AppConfig,
    ) -> JoinHandle<Result<()>> {
        let nats_client = nats_client.clone();
        let config = config.clone();
        let system_data = self.system_data.clone();

        tokio::spawn(async move {
            let stream_config = StreamConfig::new(
                config.lq_snapshot_stream_name.clone(),
                vec![config.lq_snapshot_subject_pattern.clone()],
            );

            let stream = nats_client.create_or_get_stream(stream_config).await?;

            // Create ephemeral consumer (no durable name = auto cleanup)
            let consumer = stream
                .create_consumer(jetstream::consumer::pull::Config {
                    filter_subject: "liquidity.pool.snapshot.>".to_string(),
                    deliver_policy: jetstream::consumer::DeliverPolicy::LastPerSubject,
                    ack_policy: jetstream::consumer::AckPolicy::None,
                    ..Default::default()
                })
                .await?;

            let handler = SnapshotMessageHandler::new();
            let processor = MessageProcessor::new(handler);

            // Fetch messages in batches
            loop {
                let mut messages = consumer
                    .fetch()
                    .max_messages(100)
                    .expires(Duration::from_millis(500))
                    .messages()
                    .await?;

                let mut batch_count = 0;
                while let Some(msg) = messages.next().await {
                    match msg {
                        Ok(msg) => {
                            if let Err(e) =
                                processor.process_message(msg, &system_data.clone()).await
                            {
                                info!("Failed to process message: {}", e);
                            }

                            batch_count += 1;
                        }
                        Err(e) => {
                            info!("Error receiving message: {}", e);
                        }
                    }
                }

                if batch_count == 0 {
                    break; // No more messages
                }
            }

            info!(
                "Total pools: {}, Total tokens: {} added to the system",
                system_data.pools.len(),
                system_data.tokens.len()
            );

            Ok(())
        })
    }

    fn fetch_all_curve_snapshots(
        &self,
        nats_client: &NatsClient,
        config: &AppConfig,
    ) -> JoinHandle<Result<()>> {
        let nats_client = nats_client.clone();
        let config = config.clone();
        let system_data = self.system_data.clone();

        tokio::spawn(async move {
            let stream_config = StreamConfig::new(
                config.curve_snapshot_stream_name.clone(),
                vec![config.curve_snapshot_subject_pattern.clone()],
            );

            let stream = nats_client.create_or_get_stream(stream_config).await?;

            // Create ephemeral consumer (no durable name = auto cleanup)
            let consumer = stream
                .create_consumer(jetstream::consumer::pull::Config {
                    filter_subject: "edge.curve.snapshot.*".to_string(),
                    deliver_policy: jetstream::consumer::DeliverPolicy::LastPerSubject,
                    ack_policy: jetstream::consumer::AckPolicy::None,
                    ..Default::default()
                })
                .await?;

            let handler = CurveSnapshotMessageHandler::new();
            let processor = MessageProcessor::new(handler);

            // Fetch messages in batches
            loop {
                let mut messages = consumer
                    .fetch()
                    .max_messages(100)
                    .expires(Duration::from_millis(500))
                    .messages()
                    .await?;

                let mut batch_count = 0;
                while let Some(msg) = messages.next().await {
                    match msg {
                        Ok(msg) => {
                            if let Err(e) =
                                processor.process_message(msg, &system_data.clone()).await
                            {
                                info!("Failed to process curve snapshot message: {}", e);
                            }

                            batch_count += 1;
                        }
                        Err(e) => {
                            info!("Error receiving curve snapshot message: {}", e);
                        }
                    }
                }

                if batch_count == 0 {
                    break; // No more messages
                }
            }

            Ok(())
        })
    }

    fn spawn_curve_stream(
        &self,
        nats_client: &NatsClient,
        curve_update_tx: tokio::sync::mpsc::Sender<PoolCurve>,
    ) -> JoinHandle<Result<()>> {
        let nats_client = nats_client.clone();
        let system_data = self.system_data.clone();
        let config = self.config.clone();

        tokio::spawn(async move {
            let stream_config = StreamConfig::new(
                config.curve_stream_name.clone(),
                vec![config.curve_subject_pattern.clone()],
            );
            let consumer_config = ConsumerConfig::new_durable(
                config.curve_consumer_name.clone(),
                vec![config.curve_subject_pattern.clone()],
            );

            let stream = nats_client.create_or_get_stream(stream_config).await?;

            let consumer = nats_client
                .create_or_get_consumer(&stream, consumer_config)
                .await?;

            let handler = CurveMessageHandler::new(curve_update_tx);
            let processor = MessageProcessor::new(handler);

            let mut messages = consumer.messages().await?;

            while let Some(message) = messages.next().await {
                match message {
                    Ok(msg) => {
                        if let Err(e) = processor.process_message(msg, &system_data).await {
                            info!("Failed to process curve message: {}", e);
                        }
                    }
                    Err(e) => {
                        info!("Error receiving curve message: {}", e);
                    }
                }
            }

            Ok(())
        })
    }

    fn spawn_curve_snapshot_stream(&self, nats_client: &NatsClient) -> JoinHandle<Result<()>> {
        let nats_client = nats_client.clone();
        let system_data = self.system_data.clone();
        let config = self.config.clone();

        tokio::spawn(async move {
            let stream_config = StreamConfig::new(
                config.curve_snapshot_stream_name.clone(),
                vec![config.curve_snapshot_subject_pattern.clone()],
            );
            let consumer_config = ConsumerConfig::new_durable(
                config.curve_snapshot_consumer_name.clone(),
                vec![config.curve_snapshot_subject_pattern.clone()],
            );

            let stream = nats_client.create_or_get_stream(stream_config).await?;

            let consumer = nats_client
                .create_or_get_consumer(&stream, consumer_config)
                .await?;

            let handler = CurveSnapshotMessageHandler::new();
            let processor = MessageProcessor::new(handler);

            let mut messages = consumer.messages().await?;

            while let Some(message) = messages.next().await {
                match message {
                    Ok(msg) => {
                        if let Err(e) = processor.process_message(msg, &system_data).await {
                            info!("Failed to process curve message: {}", e);
                        }
                    }
                    Err(e) => {
                        info!("Error receiving curve message: {}", e);
                    }
                }
            }

            Ok(())
        })
    }

    fn spawn_oracle_stream(&self, nats_client: &NatsClient) -> JoinHandle<Result<()>> {
        let nats_client = nats_client.clone();
        let system_data = self.system_data.clone();
        let config = self.config.clone();

        tokio::spawn(async move {
            let stream_config = StreamConfig::new(
                config.oracle_stream_name.clone(),
                vec![config.oracle_subject_pattern.clone()],
            );
            let consumer_config = ConsumerConfig::new_durable(
                config.oracle_consumer_name.clone(),
                vec![config.oracle_subject_pattern.clone()],
            );

            let stream = nats_client.create_or_get_stream(stream_config).await?;

            let consumer = nats_client
                .create_or_get_consumer(&stream, consumer_config)
                .await?;

            let handler = OracleMessageHandler::new();
            let processor = MessageProcessor::new(handler);

            let mut messages = consumer.messages().await?;

            while let Some(message) = messages.next().await {
                match message {
                    Ok(msg) => {
                        if let Err(e) = processor.process_message(msg, &system_data).await {
                            info!("Failed to process oracle message: {}", e);
                        }
                    }
                    Err(e) => {
                        info!("Error receiving oracle message: {}", e);
                    }
                }
            }

            Ok(())
        })
    }

    fn spawn_private_liquidity_stream(&self, nats_client: &NatsClient) -> JoinHandle<Result<()>> {
        let nats_client = nats_client.clone();
        let system_data = self.system_data.clone();
        let config = self.config.clone();

        tokio::spawn(async move {
            let stream_config = StreamConfig::new(
                config.private_liquidity_stream_name.clone(),
                vec![config.private_liquidity_subject_pattern.clone()],
            );
            let consumer_config = ConsumerConfig::new_durable(
                config.private_liquidity_consumer_name.clone(),
                vec![config.private_liquidity_subject_pattern.clone()],
            );

            let stream = nats_client.create_or_get_stream(stream_config).await?;

            let consumer = nats_client
                .create_or_get_consumer(&stream, consumer_config)
                .await?;

            let handler = PrivateLiquidityMessageHandler::new();
            let processor = MessageProcessor::new(handler);

            let mut messages = consumer.messages().await?;

            while let Some(message) = messages.next().await {
                match message {
                    Ok(msg) => {
                        if let Err(e) = processor.process_message(msg, &system_data).await {
                            info!("Failed to process private liquidity message: {}", e);
                        }
                    }
                    Err(e) => {
                        info!("Error receiving private liquidity message: {}", e);
                    }
                }
            }

            Ok(())
        })
    }
}
