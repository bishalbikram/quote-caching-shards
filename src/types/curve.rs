use serde::Deserialize;

/// Complete curve data for a pool
#[derive(Debug, Clone, Deserialize)]
pub struct PoolCurve {
    pub pool_meta: PoolMetadata,
    pub curve_points_zero_to_one: Vec<CurvePoint>,
    pub curve_points_one_to_zero: Vec<CurvePoint>,
    pub generated_at: u64,
}

#[derive(Debug, Clone)]
pub struct Curve {
    pub curve_points_zero_to_one: Vec<CurvePoint>,
    pub curve_points_one_to_zero: Vec<CurvePoint>,
    pub generated_at: u64,
}

impl Curve {
    pub fn new() -> Self {
        Self {
            curve_points_zero_to_one: vec![],
            curve_points_one_to_zero: vec![],
            generated_at: 0,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PoolMetadata {
    pub pool_addr: String,
    pub token0: String,
    pub token1: String,
    pub token0_decimal: u32,
    pub token1_decimal: u32,
    pub token0_chain_id: String,
    pub token1_chain_id: String,
}

/// Represents a single simulation point on the curve
#[derive(Debug, Clone, Deserialize)]
pub struct CurvePoint {
    pub input_amount: String,
    pub output_amount: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TokenOracle {
    pub token_addr: String,
    pub token_chain_id: String,
    pub price_usd: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PrivateLiquidityUpdateMessage {
    pub chain: String,
    pub feeder_id: String,
    pub tokens: Vec<PrivateLiquidity>,
    pub ts_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PrivateLiquidity {
    #[serde(rename = "tokenAddr")]
    pub token_addr: String,
    pub blockchain_id: String,
    #[serde(rename = "tokenDecimals")]
    pub token_decimals: u32,
    #[serde(rename = "tokenBalance")]
    pub token_balance: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OracleUpdateMessage {
    pub oracle_update: Vec<TokenOracle>,
    pub ts_ms: u64,
    pub seq: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Snapshot {
    pub chain: String,
    pub feeder_id: String,
    #[serde(rename = "poolData")]
    pub pool_data: PoolData,
    pub ts_ms: u64,
    pub seq: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PoolData {
    #[serde(rename = "dexType")]
    pub dex_type: String,
    pub token0: String,
    pub token1: String,
    #[serde(rename = "token0Decimal")]
    pub token0_decimal: u32,
    #[serde(rename = "token1Decimal")]
    pub token1_decimal: u32,
    #[serde(rename = "token0ChainId")]
    pub token0_chain_id: String,
    #[serde(rename = "token1ChainId")]
    pub token1_chain_id: String,
    #[serde(rename = "poolAddr")]
    pub pool_addr: String,
}
