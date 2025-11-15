use ethnum::U256;
use parking_lot::RwLock;
use petgraph::graph::NodeIndex;

use std::sync::Arc;

use crate::pool::{Pool, StepType};
use crate::tokens::token::TokenState;

pub type Path = Arc<Vec<NodeIndex>>;
pub type NodePair = (NodeIndex, NodeIndex);

#[derive(Debug, Clone)]
pub struct NewNodePair {
    pub token0: Arc<TokenState>,
    pub token1: Arc<TokenState>,
}

impl NewNodePair {
    pub fn new(token0: Arc<TokenState>, token1: Arc<TokenState>) -> Self {
        Self { token0, token1 }
    }
}

#[derive(Debug, Clone)]
pub struct TokenPair {
    pub token0: Arc<TokenState>,
    pub token1: Arc<TokenState>,
    pub pool: Arc<Pool>,
    pub zero_to_one: bool,
}

impl TokenPair {
    pub fn new(
        token0: Arc<TokenState>,
        token1: Arc<TokenState>,
        pool: Arc<Pool>,
        zero_to_one: bool,
    ) -> Self {
        Self {
            token0,
            token1,
            pool,
            zero_to_one,
        }
    }
}

#[derive(Debug, Clone)]
pub struct NewPath {
    pub path_id: u128,
    pub quote_pair: Arc<NewNodePair>,
    pub token_pairs: Arc<Vec<Arc<TokenPair>>>,
    pub last_simulation_results: Arc<RwLock<Vec<SimulationResult>>>,
    pub last_updated_at: u64,
}

impl NewPath {
    pub fn new(
        path_id: u128,
        quote_pair: Arc<NewNodePair>,
        token_pairs: Arc<Vec<Arc<TokenPair>>>,
    ) -> Self {
        Self {
            path_id,
            quote_pair,
            token_pairs,
            last_simulation_results: Arc::new(RwLock::new(Vec::new())),
            last_updated_at: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SimulationResult {
    pub input_amount: u128,
    pub output_amount: u128,
}

impl SimulationResult {
    pub fn new(input_amount: u128, output_amount: u128) -> Self {
        Self {
            input_amount,
            output_amount,
        }
    }
}

#[derive(Debug)]
pub struct PathStep {
    pub src_token: Arc<TokenState>,
    pub dst_token: Arc<TokenState>,
    pub pool: Option<Arc<Pool>>,
    pub src_amount: U256,
    pub dst_amount: U256,
    pub gas_cost_usd: u64,
    pub step_type: StepType,
}

#[derive(Debug, Default)]
pub struct BestPath {
    pub input_amount: U256,
    pub output_amount: U256,
    pub quote_with_gas_fee: U256,
    pub path: Vec<PathStep>,
}
