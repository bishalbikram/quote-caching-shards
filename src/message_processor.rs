use anyhow::Result;
use async_nats::jetstream::Message;
use async_trait::async_trait;
use tracing::{info, warn};

use std::sync::Arc;

use crate::{
    pool::{Pool, PoolId, PoolMetadata, StepType},
    system_data::DeFiSystemData,
    tokens::token::{PrivateLiquidity, TokenId, TokenMetadata, TokenState},
    types::curve::{
        Curve, OracleUpdateMessage, PoolCurve, PrivateLiquidityUpdateMessage, Snapshot,
    },
};

#[async_trait]
pub trait MessageHandler: Send + Sync {
    async fn handle_message(
        &self,
        message: Message,
        system_data: &Arc<DeFiSystemData>,
    ) -> Result<()>;
}

pub struct MessageProcessor<H: MessageHandler> {
    handler: H,
}

impl<H: MessageHandler> MessageProcessor<H> {
    pub fn new(handler: H) -> Self {
        Self { handler }
    }

    pub async fn process_message(
        &self,
        message: Message,
        system_data: &Arc<DeFiSystemData>,
    ) -> Result<()> {
        match self.handler.handle_message(message, system_data).await {
            Ok(()) => Ok(()),
            Err(e) => {
                warn!("Error processing message: {}", e);
                Err(e)
            }
        }
    }
}

pub struct CurveMessageHandler {
    curve_update_tx: tokio::sync::mpsc::Sender<PoolCurve>,
}

impl CurveMessageHandler {
    pub fn new(curve_update_tx: tokio::sync::mpsc::Sender<PoolCurve>) -> Self {
        Self { curve_update_tx }
    }
}

#[async_trait]
impl MessageHandler for CurveMessageHandler {
    async fn handle_message(
        &self,
        message: Message,
        _system_data: &Arc<DeFiSystemData>,
    ) -> Result<()> {
        info!("Received curve update: {:?}", message.message.subject);

        let curve: PoolCurve = serde_json::from_slice(&message.message.payload)
            .expect("Failed to deserialize pool curve");

        if let Err(e) = message.ack().await {
            warn!("Failed to ack curve update: {:?}", e);
            return Ok(());
        }

        let res = self.curve_update_tx.send(curve).await;
        if let Err(e) = res {
            warn!("Failed to send curve update: {:?}", e);
            return Ok(());
        }

        Ok(())
    }
}

pub struct OracleMessageHandler;

impl OracleMessageHandler {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl MessageHandler for OracleMessageHandler {
    async fn handle_message(
        &self,
        message: Message,
        system_data: &Arc<DeFiSystemData>,
    ) -> Result<()> {
        info!("Received oracle update: {:?}", message.message.subject);

        let oracle_delta: OracleUpdateMessage = serde_json::from_slice(&message.message.payload)
            .expect("Failed to deserialize oracle delta");

        let token_id = TokenId::new(
            oracle_delta.oracle_update[0].token_chain_id.clone(),
            oracle_delta.oracle_update[0].token_addr.clone(),
        );

        let token = system_data.tokens.get(&token_id);
        if let Some(token) = token {
            token
                .update_price(oracle_delta.oracle_update[0].price_usd.clone())
                .unwrap();
            info!("Updated price for token: {:?}", token_id);
        } else {
            info!("Token not found, skipping price update: {:?}", token_id);
        }

        if let Err(e) = message.ack().await {
            warn!("Failed to ack oracle update: {:?}", e);
            return Ok(());
        }

        Ok(())
    }
}

pub struct PrivateLiquidityMessageHandler;

impl PrivateLiquidityMessageHandler {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl MessageHandler for PrivateLiquidityMessageHandler {
    async fn handle_message(
        &self,
        message: Message,
        system_data: &Arc<DeFiSystemData>,
    ) -> Result<()> {
        info!(
            "Received private liquidity update: {:?}",
            message.message.subject
        );

        let private_liquidity_update: PrivateLiquidityUpdateMessage =
            serde_json::from_slice(&message.message.payload)
                .expect("Failed to deserialize private liquidity update");

        for private_liquidity in private_liquidity_update.tokens {
            let token_id = TokenId::new(
                private_liquidity.blockchain_id.clone(),
                private_liquidity.token_addr.clone(),
            );

            let token = system_data.tokens.get(&token_id);
            if let Some(token) = token {
                token
                    .update_private_liquidity(private_liquidity.token_balance.clone())
                    .expect("Failed to update private liquidity");
                info!("Updated private liquidity for token: {:?}", token_id);
            } else {
                info!(
                    "Token not found, skipping private liquidity update: {:?}",
                    token_id
                );
            }
        }

        if let Err(e) = message.ack().await {
            warn!("Failed to ack private liquidity update: {:?}", e);
            return Ok(());
        }

        Ok(())
    }
}

pub struct SnapshotMessageHandler;

impl SnapshotMessageHandler {
    pub fn new() -> Self {
        Self
    }

    pub fn ensure_tokens_exist(
        &self,
        system_data: &Arc<DeFiSystemData>,
        token0_id: &TokenId,
        token1_id: &TokenId,
        snapshot: &Snapshot,
    ) -> Result<(Arc<TokenState>, Arc<TokenState>)> {
        // Get or insert token0
        let token0 = {
            let entry = system_data
                .tokens
                .entry(token0_id.clone())
                .or_insert_with(|| {
                    info!("Token: {:?} not found, adding to system", token0_id);
                    let metadata = TokenMetadata::new(
                        token0_id.token_addr.clone(),
                        snapshot.pool_data.token0_decimal.clone(),
                        token0_id.chain_id.clone(),
                    );
                    let private_liquidity = PrivateLiquidity::new(0);
                    Arc::new(TokenState::new(metadata, private_liquidity))
                });

            entry.clone()
        };

        // Get or insert token1
        let token1 = {
            let entry = system_data
                .tokens
                .entry(token1_id.clone())
                .or_insert_with(|| {
                    info!("Token: {:?} not found, adding to system", token1_id);
                    let metadata = TokenMetadata::new(
                        token1_id.token_addr.clone(),
                        snapshot.pool_data.token1_decimal.clone(),
                        token1_id.chain_id.clone(),
                    );
                    let private_liquidity = PrivateLiquidity::new(0);
                    Arc::new(TokenState::new(metadata, private_liquidity))
                });

            entry.clone()
        };

        Ok((token0, token1))
    }

    fn create_and_add_pool(
        &self,
        system_data: &Arc<DeFiSystemData>,
        pool_id: PoolId,
        token0: Arc<TokenState>,
        token1: Arc<TokenState>,
        snapshot: &Snapshot,
    ) -> Result<()> {
        let Ok(step_type) = StepType::try_from(snapshot.pool_data.dex_type.as_str()) else {
            warn!("Unknown dex type: {:?}", snapshot.pool_data.dex_type);
            return Ok(());
        };

        let pool_metadata = Arc::new(PoolMetadata::new(
            pool_id.clone(),
            token0,
            token1,
            snapshot.pool_data.token0_decimal.clone(),
            snapshot.pool_data.token1_decimal.clone(),
            step_type,
        ));

        let curve = parking_lot::RwLock::new(Curve::new());
        let pool = Pool::new(pool_metadata, Arc::new(curve));
        system_data.pools.insert(pool_id, Arc::new(pool));

        Ok(())
    }
}

#[async_trait]
impl MessageHandler for SnapshotMessageHandler {
    async fn handle_message(
        &self,
        message: Message,
        system_data: &Arc<DeFiSystemData>,
    ) -> Result<()> {
        let snapshot: Snapshot = serde_json::from_slice(&message.message.payload)
            .expect("Failed to deserialize snapshot");

        info!("Received LQ snapshot: {:?}", message.message.subject);

        let pool_id = PoolId::new(
            snapshot.pool_data.token0_chain_id.clone(),
            snapshot.pool_data.pool_addr.clone(),
        );

        let token0_id = TokenId::new(
            snapshot.pool_data.token0_chain_id.clone(),
            snapshot.pool_data.token0.clone(),
        );
        let token1_id = TokenId::new(
            snapshot.pool_data.token1_chain_id.clone(),
            snapshot.pool_data.token1.clone(),
        );

        // Ensure tokens exist and get their handles
        let (token0, token1) =
            self.ensure_tokens_exist(system_data, &token0_id, &token1_id, &snapshot)?;

        // Check if pool already exists
        if !system_data.pools.contains_key(&pool_id) {
            // Create and add pool
            info!("Adding pool to system: {:?}", pool_id);
            self.create_and_add_pool(system_data, pool_id, token0, token1, &snapshot)?;
        }

        if let Err(e) = message.ack().await {
            warn!("Failed to ack snapshot message: {:?}", e);
            return Ok(());
        }

        Ok(())
    }
}

pub struct CurveSnapshotMessageHandler;

impl CurveSnapshotMessageHandler {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl MessageHandler for CurveSnapshotMessageHandler {
    async fn handle_message(
        &self,
        message: Message,
        system_data: &Arc<DeFiSystemData>,
    ) -> Result<()> {
        info!(
            "Received curve snapshot update: {:?}",
            message.message.subject
        );

        let curve: PoolCurve = serde_json::from_slice(&message.message.payload)
            .expect("Failed to deserialize pool curve");

        if let Err(e) = message.ack().await {
            warn!("Failed to ack curve snapshot update: {:?}", e);
            return Ok(());
        }

        let pool_id = PoolId::new(
            curve.pool_meta.token0_chain_id.clone(),
            curve.pool_meta.pool_addr.clone(),
        );

        let pool = system_data.pools.get(&pool_id);
        if let Some(pool) = pool {
            let mut pool_curve = pool.curve.write();
            pool_curve.curve_points_zero_to_one = curve.curve_points_zero_to_one.clone();
            pool_curve.curve_points_one_to_zero = curve.curve_points_one_to_zero.clone();
            pool_curve.generated_at = curve.generated_at;

            info!("Updated curve snapshot for pool: {:?}", pool_id);
        } else {
            warn!(
                "Pool not found, skipping curve snapshot update: {:?}",
                pool_id
            );
        }

        Ok(())
    }
}
