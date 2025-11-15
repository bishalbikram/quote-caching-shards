use parking_lot::RwLock;
use tracing::warn;

use std::sync::Arc;

use crate::{
    graph::types::{NewNodePair, NewPath},
    tokens::token::TokenState,
    types::curve::Curve,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepType {
    Swap,
    Bridge,
    DeliverUserFund,
    Wrap,
    Unwrap,
    XVaultSwap,
    XVaultBridge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DexError {
    UnknownDexType,
}

impl TryFrom<&str> for StepType {
    type Error = DexError;

    fn try_from(value: &str) -> Result<Self, DexError> {
        match value {
            "UniswapV2" => Ok(StepType::Swap),
            "UniswapV3" => Ok(StepType::Swap),
            "RaydiumV3" => Ok(StepType::Swap),
            "CetusV3" => Ok(StepType::Swap),
            "XCall" => Ok(StepType::Bridge),
            "Springsui" => Ok(StepType::Swap),
            "StabilityFund" => Ok(StepType::Swap),
            "XAssetsSpoke" => Ok(StepType::XVaultBridge),
            "XVaultAssets" => Ok(StepType::XVaultSwap),
            _ => {
                warn!("Unknown dex type: {}", value);
                return Err(DexError::UnknownDexType);
            }
        }
    }
}

#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct PoolId {
    pub chain_id: String,
    pub pool_addr: String,
}

#[derive(Debug, Clone)]
pub struct PoolMetadata {
    pub pool_id: PoolId,
    pub token0: Arc<TokenState>,
    pub token1: Arc<TokenState>,
    pub token0_decimal: u32,
    pub token1_decimal: u32,
    pub step_type: StepType,
}

#[derive(Debug, Clone)]
pub struct Pool {
    /// Metadata of the pool
    pub metadata: Arc<PoolMetadata>,

    /// Liquidity Curve of the pool
    pub curve: Arc<RwLock<Curve>>,

    // List of paths that pass through this pool
    pub paths: Arc<RwLock<Vec<Arc<NewPath>>>>,

    // List of quote pairs
    pub quote_pairs: Arc<RwLock<Vec<Arc<NewNodePair>>>>,
}

impl Pool {
    pub fn new(metadata: Arc<PoolMetadata>, curve: Arc<RwLock<Curve>>) -> Self {
        Self {
            metadata,
            curve,
            paths: Arc::new(RwLock::new(Vec::new())),
            quote_pairs: Arc::new(RwLock::new(Vec::new())),
        }
    }
}

impl PoolMetadata {
    pub fn new(
        pool_id: PoolId,
        token0: Arc<TokenState>,
        token1: Arc<TokenState>,
        token0_decimal: u32,
        token1_decimal: u32,
        step_type: StepType,
    ) -> Self {
        Self {
            pool_id,
            token0,
            token1,
            token0_decimal,
            token1_decimal,
            step_type,
        }
    }
}

impl PoolId {
    pub fn new(chain_id: String, pool_addr: String) -> Self {
        Self {
            chain_id,
            pool_addr,
        }
    }
}
