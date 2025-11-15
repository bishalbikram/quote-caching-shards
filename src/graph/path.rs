use parking_lot::RwLock;
use petgraph::graph::NodeIndex;

use std::sync::Arc;

use crate::graph::types::{NewNodePair, SimulationResult, TokenPair};
use crate::pool::{Pool, StepType};
use crate::tokens::token::TokenState;

pub type Path = Arc<Vec<NodeIndex>>;
pub type NodePair = (NodeIndex, NodeIndex);

#[derive(Debug, Clone)]
pub struct NewPath {
    pub node_pairs: Arc<Vec<Arc<NewNodePair>>>,
    pub token_pairs: Arc<Vec<Arc<TokenPair>>>,
    pub last_simulation_results: Arc<RwLock<Vec<SimulationResult>>>,
    pub last_updated_at: u64,
}

impl NewPath {
    pub fn new(
        node_pairs: Arc<Vec<Arc<NewNodePair>>>,
        token_pairs: Arc<Vec<Arc<TokenPair>>>,
    ) -> Self {
        Self {
            node_pairs,
            token_pairs,
            last_simulation_results: Arc::new(RwLock::new(Vec::new())),
            last_updated_at: 0,
        }
    }
}
