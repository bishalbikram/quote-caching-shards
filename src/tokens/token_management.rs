use once_cell::sync::Lazy;
use std::{collections::HashMap, sync::Arc};
use tracing::{info, warn};

use crate::{
    pool::{Pool, PoolId, PoolMetadata, StepType},
    system_data::DeFiSystemData,
    tokens::token::{PrivateLiquidity, TokenId, TokenMetadata, TokenState},
    types::curve::Curve,
};

pub type WrappedTokenList = Vec<WrappedTokenInfo>;

pub static WRAPPED_TOKEN_LIST: Lazy<WrappedTokenList> = Lazy::new(|| {
    vec![
        // Arbitrum
        WrappedTokenInfo::new(
            "23".to_string(),
            "0x82af49447d8a07e3bd95bd0d56f35241523fbab1".to_string(),
            "0x0000000000000000000000000000000000000000".to_string(),
        ),
        // Polygon
        WrappedTokenInfo::new(
            "5".to_string(),
            "0x0d500b1d8e8ef31e21c99d1db9a6444d3adf1270".to_string(),
            "0x0000000000000000000000000000000000000000".to_string(),
        ),
        // BSC
        WrappedTokenInfo::new(
            "4".to_string(),
            "0xbb4cdb9cbd36b01bd1cbaebf2de08d9173bc095c".to_string(),
            "0x0000000000000000000000000000000000000000".to_string(),
        ),
        // Base
        WrappedTokenInfo::new(
            "30".to_string(),
            "0x4200000000000000000000000000000000000006".to_string(),
            "0x0000000000000000000000000000000000000000".to_string(),
        ),
        // Optimism
        WrappedTokenInfo::new(
            "24".to_string(),
            "0x4200000000000000000000000000000000000006".to_string(),
            "0x0000000000000000000000000000000000000000".to_string(),
        ),
        // Avax
        WrappedTokenInfo::new(
            "6".to_string(),
            "0xb31f66aa3c1e785363f0875a1b74e27b85fd66c7".to_string(),
            "0x0000000000000000000000000000000000000000".to_string(),
        ),
        // Sonic
        WrappedTokenInfo::new(
            "146".to_string(),
            "0x039e2fb66102314ce7b64ce5ce3e5183bc94ad38".to_string(),
            "0x0000000000000000000000000000000000000000".to_string(),
        ),
        // Icon
        WrappedTokenInfo::new(
            "1768124270".to_string(),
            "cx2609b924e33ef00b648a409245c7ea394c467824".to_string(),
            "cx0000000000000000000000000000000000000000".to_string(),
        ),
        // Solana
        WrappedTokenInfo::new(
            "1".to_string(),
            "So11111111111111111111111111111111111111112".to_string(),
            "11111111111111111111111111111111".to_string().to_string(),
        ),
    ]
});
pub static WRAPPED_TOKEN_MAP: Lazy<HashMap<String, WrappedTokenInfo>> = Lazy::new(|| {
    let token_list = WRAPPED_TOKEN_LIST
        .iter()
        .cloned()
        .collect::<WrappedTokenList>();

    let mut token_map = HashMap::new();
    for token_info in token_list {
        token_map.insert(token_info.chain_id.clone(), token_info);
    }
    token_map
});

#[derive(Debug, Clone)]
pub struct WrappedTokenInfo {
    pub chain_id: String,
    pub token_addr: String,
    pub native_addr: String,
}

impl WrappedTokenInfo {
    pub fn new(chain_id: String, token_addr: String, native_addr: String) -> Self {
        Self {
            chain_id,
            token_addr,
            native_addr,
        }
    }
}

pub struct WrappedAssetManagemet {
    system_data: Arc<DeFiSystemData>,
}

impl WrappedAssetManagemet {
    pub fn new(system_data: Arc<DeFiSystemData>) -> Self {
        Self { system_data }
    }

    pub fn setup_wrapped_tokens_and_pools(&self) {
        info!(
            "Setup wrapped tokens of length: {} ",
            WRAPPED_TOKEN_LIST.len()
        );

        for token_info in WRAPPED_TOKEN_LIST.iter() {
            let chain_id = token_info.chain_id.clone();
            let native_addr = token_info.native_addr.clone();
            let wrapped_token_addr = token_info.token_addr.clone();

            let wrapped_token = TokenId::new(chain_id.clone(), wrapped_token_addr.clone());
            let native_token = TokenId::new(chain_id.clone(), native_addr.clone());

            // Check if the wrapped token is added to the token list
            let token1 = match self.system_data.tokens.get(&wrapped_token) {
                Some(token) => token.clone(),
                None => {
                    warn!("Wrapped token not found in the token list: {wrapped_token:?}");
                    continue;
                }
            };

            // Create pool metadata for the wrapped pool
            let mut pool_metadata = PoolMetadata::new(
                PoolId::new(chain_id.clone(), native_addr.clone()),
                token1.clone(),
                token1.clone(),
                token1.metadata.decimals,
                token1.metadata.decimals,
                StepType::Wrap,
            );

            match self.system_data.tokens.get(&native_token) {
                Some(token0) => {
                    // Update pool metadata with native token
                    pool_metadata.token0 = token0.clone();
                    info!("Native token already exists in the token list: {native_token:?}");
                }
                None => {
                    info!("Adding native token to the token list: {native_token:?}");

                    let mut token_metadata = TokenMetadata::new(
                        native_addr.clone(),
                        token1.metadata.decimals,
                        chain_id.clone(),
                    );

                    token_metadata.is_native = true;

                    let token0 =
                        Arc::new(TokenState::new(token_metadata, PrivateLiquidity::new(0)));

                    // Add native token to the list of tokens
                    self.system_data.tokens.insert(native_token, token0.clone());

                    // Update pool metadata with native token
                    pool_metadata.token0 = token0.clone();
                }
            };

            // Add wrapped pool between native token and wrapped token
            self.add_wrapped_pool(Arc::new(pool_metadata));
        }

        info!("Setup wrapped tokens and pools successfully!");
    }

    pub fn add_wrapped_pool(&self, pool_metadata: Arc<PoolMetadata>) {
        info!(
            "Adding wrapped pool between native token and wrapped token: {:?} <-> {:?}",
            pool_metadata.token0, pool_metadata.token1
        );

        // Create pool between native and wrapped token
        let chain_id = pool_metadata.pool_id.chain_id.clone();
        let pool_id = pool_metadata.pool_id.clone();

        if self.system_data.pools.contains_key(&pool_metadata.pool_id) {
            info!(
                "Wrapped pool already exists in the pool list: {:?}",
                pool_id
            );
            return;
        }

        let mut pool = Pool::new(
            pool_metadata,
            Arc::new(parking_lot::RwLock::new(Curve::new())),
        );

        // TODO: Remove this once we have a more generic way to handle wrapped pools
        // Check if the wrapped pool is for ICON
        if chain_id == "1768124270".to_string() {
            // Get wICX / sICX pool id
            let pool_id = PoolId::new(chain_id, "0x50".to_string());

            // Get wICX / sICX pool on Icon chain
            let Some(icon_pool) = self.system_data.pools.get(&pool_id) else {
                warn!("wICX / sICX pool is not added to the pool list : {pool_id:?}");
                return;
            };

            pool.curve = icon_pool.curve.clone();
        }

        // Add wrapped pool to the list of pools
        self.system_data.pools.insert(pool_id, Arc::new(pool));
    }
}
