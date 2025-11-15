use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Simulation {
    pub input: u128,
    pub output: u128,
    pub path_index: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SimulationData {
    pub token_0: String,
    pub token_1: String,
    pub paths: Vec<Vec<String>>,
    pub token0_token1: Vec<Simulation>,
    pub timestamp: u128,
}
