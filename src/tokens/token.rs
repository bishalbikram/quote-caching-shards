use parking_lot;
use std::fmt::Display;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{
    sync::Arc,
    time::{self, Instant},
};
use tracing::info;

use crate::tokens::token_management::WRAPPED_TOKEN_MAP;
use crate::utils::{float_to_fixed, get_current_time};

// ============================================================================
// Token Data Structure (Graph Nodes)
// ============================================================================

pub const PRICE_SCALE: u64 = 1_000_000;

// Token Identifier
#[derive(serde::Serialize, Debug, Clone, Hash, Eq, PartialEq)]
pub struct TokenId {
    pub chain_id: String,
    pub token_addr: String,
}

impl TokenId {
    pub fn new(chain_id: String, token_addr: String) -> Self {
        Self {
            chain_id,
            token_addr,
        }
    }
}

impl Display for TokenId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.chain_id, self.token_addr)
    }
}

#[derive(Debug, Clone)]
pub struct TokenMetadata {
    pub token_id: TokenId,
    pub token_addr: String,
    pub decimals: u32,
    pub chain_id: String,
    pub is_native: bool,
    pub is_wrapped: bool,
    pub is_hub_asset: bool,
}

impl TokenMetadata {
    pub fn new(token_addr: String, decimals: u32, chain_id: String) -> Self {
        let is_native = match WRAPPED_TOKEN_MAP.get(&chain_id) {
            Some(token_info) => token_info.native_addr == token_addr,
            None => false,
        };
        let is_wrapped = match WRAPPED_TOKEN_MAP.get(&chain_id) {
            Some(token_info) => token_info.token_addr == token_addr,
            None => false,
        };
        let is_hub_asset = chain_id == "146";

        Self {
            token_id: TokenId::new(chain_id.clone(), token_addr.clone()),
            token_addr,
            decimals,
            chain_id: chain_id.clone(),
            is_native,
            is_wrapped,
            is_hub_asset,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PrivateLiquidity {
    pub amount: u128,
    pub last_update: Instant,
}

impl PrivateLiquidity {
    pub fn new(amount: u128) -> Self {
        Self {
            amount,
            last_update: time::Instant::now(),
        }
    }

    pub fn update(&mut self, amount: u128) {
        self.amount = amount;
        self.last_update = time::Instant::now();
    }
}

#[derive(Debug)]
pub struct TokenState {
    // Immutable metadata
    pub metadata: Arc<TokenMetadata>,

    // Private liquidity for Hub Asset
    pub private_liquidity: Arc<parking_lot::RwLock<PrivateLiquidity>>,

    // Frequently updated price of token in USD (atomic for lock-free reads)
    // Stored as fixed-point integer
    pub price_usd: AtomicU64,

    // Unix timestamp
    pub last_price_update: AtomicU64,
}

impl TokenState {
    pub fn new(metadata: TokenMetadata, private_liquidity: PrivateLiquidity) -> Self {
        Self {
            metadata: Arc::new(metadata),
            private_liquidity: Arc::new(parking_lot::RwLock::new(private_liquidity)),
            price_usd: AtomicU64::new(0),
            last_price_update: AtomicU64::new(0),
        }
    }

    pub fn update_price(&self, price_usd: String) -> anyhow::Result<()> {
        let price = price_usd.parse::<f64>()?;
        let fixed_price = float_to_fixed(price, PRICE_SCALE);

        self.price_usd.store(fixed_price, Ordering::Relaxed);

        let current_time = get_current_time()?;
        self.last_price_update
            .store(current_time, Ordering::Release);

        info!("Token price updated: {:?}", self.metadata.token_id);

        Ok(())
    }

    pub fn update_private_liquidity(&self, amount: String) -> anyhow::Result<()> {
        let balance = amount.parse::<u128>()?;
        self.private_liquidity.write().update(balance);

        info!(
            "Token private liquidity updated: {:?}",
            self.metadata.token_id
        );

        Ok(())
    }

    pub fn get_usd_price(&self) -> u64 {
        self.price_usd.load(Ordering::Relaxed)
    }
}
