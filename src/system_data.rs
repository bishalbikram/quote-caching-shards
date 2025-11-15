use anyhow::Result;
use dashmap::DashMap;

use std::sync::Arc;

use crate::{
    pool::{Pool, PoolId},
    tokens::token::{TokenId, TokenState},
};

// ============================================================================
// Global System State
// ============================================================================
pub struct DeFiSystemData {
    // Global token registry
    pub tokens: Arc<DashMap<TokenId, Arc<TokenState>>>,

    // Global pool registry
    pub pools: Arc<DashMap<PoolId, Arc<Pool>>>,
}

impl DeFiSystemData {
    pub fn new() -> Self {
        Self {
            tokens: Arc::new(DashMap::new()),
            pools: Arc::new(DashMap::new()),
        }
    }

    pub fn get_hub_tokens(&self) -> Result<Vec<Arc<TokenState>>> {
        let hub_tokens = self
            .tokens
            .iter()
            .filter(|token| token.metadata.is_hub_asset == true)
            .map(|token| token.value().clone())
            .collect::<Vec<_>>();

        Ok(hub_tokens)
    }
}
