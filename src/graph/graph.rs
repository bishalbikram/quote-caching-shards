use anyhow::Result;
use dashmap::DashMap;
use ethnum::U256;
use parking_lot::RwLock;
use petgraph::algo::all_simple_paths;
use petgraph::graph::{DiGraph, NodeIndex};
use tracing::{debug, info, warn};

use std::{hash::RandomState, sync::Arc, time::Instant};

use crate::graph::types::{BestPath, NewNodePair, NewPath, NodePair, Path, PathStep, TokenPair};
use crate::pool::{Pool, StepType};
use crate::runtime::RAYON_POOL;
use crate::simulate::swap;
use crate::system_data::DeFiSystemData;
use crate::tokens::token::{TokenId, TokenState};
use crate::utils::pricing::DeFiCalculator;

pub struct GraphBuilder {
    pub system_data: Arc<DeFiSystemData>,
    pub graph: RwLock<DiGraph<Arc<TokenState>, Arc<Pool>>>,

    pub nodes: DashMap<TokenId, NodeIndex>,

    /// All known precomputed paths between token pairs.
    pub paths: DashMap<NodePair, Arc<Vec<Arc<NewPath>>>>,

    pub paths_list: DashMap<u128, Arc<NewPath>>,
}

impl GraphBuilder {
    pub fn new(system_data: Arc<DeFiSystemData>) -> Self {
        Self {
            system_data,
            nodes: DashMap::new(),
            graph: RwLock::new(DiGraph::new()),
            paths: DashMap::new(),
            paths_list: DashMap::new(),
        }
    }

    pub fn add_pool(
        &self,
        pool: Arc<Pool>,
        token0: Arc<TokenState>,
        token1: Arc<TokenState>,
    ) -> Result<()> {
        let mut graph = self.graph.write();

        let node0 = match self.nodes.get(&token0.metadata.token_id) {
            Some(node) => *node,
            None => {
                let node = graph.add_node(token0.clone());
                self.nodes
                    .insert(token0.metadata.token_id.clone(), node.clone());
                node
            }
        };
        let node1 = match self.nodes.get(&token1.metadata.token_id) {
            Some(node) => *node,
            None => {
                let node = graph.add_node(token1.clone());
                self.nodes
                    .insert(token1.metadata.token_id.clone(), node.clone());
                node
            }
        };

        graph.add_edge(node0, node1, pool.clone());
        graph.add_edge(node1, node0, pool.clone());

        info!(
            "Added new edge from {:?} <-> {:?} | pool address: {:?}",
            token0.metadata.token_id, token1.metadata.token_id, pool.metadata.pool_id
        );

        Ok(())
    }

    pub fn build_graph(&self) -> Result<()> {
        info!(
            "Start building graph of Pools length: {:?} | Tokens length: {:?}",
            self.system_data.pools.len(),
            self.system_data.tokens.len()
        );

        let pools = self.system_data.pools.clone();
        for pool in pools.iter() {
            self.add_pool(
                pool.clone(),
                pool.metadata.token0.clone(),
                pool.metadata.token1.clone(),
            )?;
        }

        Ok(())
    }

    pub fn find_all_paths_between_nodes(
        &self,
        node0: &NodeIndex,
        node1: &NodeIndex,
    ) -> Result<Vec<Path>> {
        let paths: Vec<Path> = all_simple_paths::<Vec<_>, _, RandomState>(
            &*self.graph.read(),
            *node0,
            *node1,
            0,
            Some(8),
        )
        .map(|path| Arc::new(path))
        .collect();

        return Ok(paths);
    }

    pub fn find_all_paths_between_tokens(
        &self,
        token0: &TokenId,
        token1: &TokenId,
    ) -> Result<Arc<Vec<Arc<NewPath>>>> {
        let node0 = self.nodes.get(token0).unwrap();
        let node1 = self.nodes.get(token1).unwrap();

        let key = (*node0, *node1);
        if let Some(path) = self.paths.get(&key) {
            return Ok(path.clone());
        }

        Ok(Arc::new(Vec::new()))
    }

    pub fn find_all_paths_between_source_token(
        &self,
        token_src: Arc<TokenState>,
        token_dst: Arc<TokenState>,
    ) -> Result<Arc<Vec<Arc<NewPath>>>> {
        let token_src_id = &token_src.metadata.token_id;
        let token_dst_id = &token_dst.metadata.token_id;

        info!(
            "Try to get paths between {:?} and {:?}",
            token_src_id, token_dst_id
        );

        let paths = self.find_all_paths_between_tokens(token_src_id, token_dst_id)?;

        info!(
            "Length of: {:?} paths found between {:?} and {:?}",
            paths.len(),
            token_src_id,
            token_dst_id
        );

        Ok(paths)
    }

    pub fn find_all_paths_between_liquidity_tokens(
        &self,
        token_src: Arc<TokenState>,
        token_dst: Arc<TokenState>,
    ) -> Result<Arc<Vec<Arc<NewPath>>>> {
        let token_src_id = &token_src.metadata.token_id;
        let token_dst_id = &token_dst.metadata.token_id;

        info!(
            "Try to get paths between {:?} and {:?}",
            token_src_id, token_dst_id
        );

        let paths = self.find_all_paths_between_tokens(token_src_id, token_dst_id)?;

        info!(
            "Length of: {:?} paths found between {:?} and {:?}",
            paths.len(),
            token_src_id,
            token_dst_id
        );

        Ok(paths)
    }

    pub fn cache_all_paths_between_hub_assets(&self) -> Result<()> {
        // Get a list of all the Hub Tokens
        let tokens = self.system_data.get_hub_tokens()?;

        let instant_start = Instant::now();
        info!("Finding all paths between {:?} tokens", tokens.len());

        RAYON_POOL.scope(|scope| {
            for i in 0..tokens.len() {
                for j in 0..tokens.len() {
                    // Skip self-to-self
                    if i == j {
                        continue;
                    }

                    let token0 = &tokens[i];
                    let token1 = &tokens[j];

                    // If either token is not found in the nodes, skip
                    let Some(node0) = self.nodes.get(&token0.metadata.token_id) else {
                        debug!("Token {:?} not found in nodes", token0.metadata.token_id);
                        continue;
                    };
                    let Some(node1) = self.nodes.get(&token1.metadata.token_id) else {
                        debug!("Token {:?} not found in nodes", token1.metadata.token_id);
                        continue;
                    };

                    // If the paths are already cached, skip
                    if self.paths.get(&(*node0, *node1)).is_some() {
                        continue;
                    }

                    // Spawn a task to find the paths between the two tokens
                    scope.spawn(move |_| {
                        info!(
                            "Finding all paths between tokens: {:?} and {:?}",
                            token0.metadata.token_id, token1.metadata.token_id
                        );

                        let Ok(paths) = self.find_all_paths_between_nodes(&node0, &node1) else {
                            debug!(
                                "No paths found between tokens: {:?} and {:?}",
                                token0.metadata.token_id, token1.metadata.token_id
                            );
                            return;
                        };

                        let mut new_paths = Vec::new();

                        for path in paths.iter() {
                            let mut token_pairs = Vec::new();

                            let mut pools = Vec::new();

                            // Here, we check each step in the path and add the path to the reverse index for the pool
                            for step in 0..path.len() - 1 {
                                let node0 = path[step];
                                let node1 = path[step + 1];

                                let graph = self.graph.read();
                                let edge = graph.find_edge(node0, node1);

                                if let Some(edge) = edge {
                                    let Some(pool) = graph.edge_weight(edge) else {
                                        debug!("Pool not found for edge: {:?}", edge);
                                        return;
                                    };

                                    let token0 = graph.node_weight(node0).unwrap();
                                    let token1 = graph.node_weight(node1).unwrap();

                                    let zero_to_one = token0.metadata.token_id
                                        == pool.metadata.token0.metadata.token_id;

                                    let token_pair = TokenPair::new(
                                        token0.clone(),
                                        token1.clone(),
                                        pool.clone(),
                                        zero_to_one,
                                    );

                                    token_pairs.push(Arc::new(token_pair));

                                    pools.push(pool.clone());
                                }
                            }

                            if path.len() > 0 {
                                let token0 = token_pairs.first().unwrap().token0.clone();
                                let token1 = token_pairs.last().unwrap().token1.clone();

                                let quote_pair =
                                    Arc::new(NewNodePair::new(token0.clone(), token1.clone()));

                                let path_id = self.paths_list.len() as u128;
                                let new_path = Arc::new(NewPath::new(
                                    path_id,
                                    quote_pair.clone(),
                                    Arc::new(token_pairs),
                                ));

                                // Add path to each associated pool paths list
                                pools.iter().for_each(|pool| {
                                    pool.paths.write().push(new_path.clone());
                                    pool.quote_pairs.write().push(quote_pair.clone());
                                });

                                new_paths.push(new_path.clone());

                                // // Update global paths list
                                // self.paths_list.insert(path_id, new_path.clone());

                                if new_path.token_pairs.len() == 1
                                    || new_path.token_pairs.len() == 2
                                {
                                    info!(
                                        "Path with just one or two length found {:?} and {:?} and length: {:?}",
                                        token0.metadata.token_id, token1.metadata.token_id, new_path.token_pairs.len()
                                    );
                                }
                            }
                        }

                        // info!("Total paths length: {:?}", paths.len());

                        // Add this path to the main index
                        self.paths.insert((*node0, *node1), Arc::new(new_paths));
                    });
                }
            }
        });

        info!(
            "Time taken to cache {:?} paths between hub assets: {:?} seconds",
            self.paths.len(),
            instant_start.elapsed()
        );
        info!(
            "Caching done. Found paths between {:?} tokens",
            tokens.len()
        );

        Ok(())
    }

    pub fn simulate_one_path_v2(
        &self,
        path: &Arc<NewPath>,
        amount: U256,
        _exact_input: bool,
    ) -> Result<Vec<PathStep>> {
        // let amount = BigUint::from(amount.as_u128());

        let mut path_steps = Vec::new();
        let mut input_amount = amount.clone();

        // Loop on each step of the path
        for step in 0..path.token_pairs.len() {
            // For each step, we get the token src, dst and pool handler so we can simulate the swap
            let token_src = path.token_pairs[step].token0.clone();
            let token_dst = path.token_pairs[step].token1.clone();
            let pool = Some(path.token_pairs[step].pool.clone());
            let mut step_type = path.token_pairs[step].pool.metadata.step_type.clone();

            let mut swap_res = U256::from(0_u32);
            let mut pool_id = None;

            if step_type == StepType::Swap || step_type == StepType::XVaultSwap {
                if let Some(pool) = pool.clone() {
                    let pool_curve = pool.curve.read();
                    pool_id = Some(pool.metadata.pool_id.clone());

                    if pool_curve.curve_points_zero_to_one.len() == 0
                        || pool_curve.curve_points_one_to_zero.len() == 0
                    {
                        warn!("Edge Curve not found for pool: {:?}", pool.metadata.pool_id);
                        return Ok(Vec::new());
                    }

                    let zero_for_one =
                        &token_src.metadata.token_id == &pool.metadata.token0.metadata.token_id;

                    swap_res = swap(pool_curve, zero_for_one, input_amount.clone(), true)?;
                }
            } else if step_type == StepType::Wrap || step_type == StepType::Unwrap {
                // if zero_for_one is true, we need to wrap token0 to token1. Otherwise, we need to wrap token1 to token0
                // TODO: This step is different for icon chain so make it more generic

                if pool.is_none() {
                    warn!("Pool is none for step {:?}", step_type);
                    return Ok(Vec::new());
                }
                let pool = pool.clone().unwrap();
                let zero_for_one =
                    &token_src.metadata.token_id == &pool.metadata.token0.metadata.token_id;

                swap_res = input_amount.clone();
                if zero_for_one {
                    step_type = StepType::Wrap;
                } else {
                    step_type = StepType::Unwrap;
                }
            } else {
                swap_res = input_amount.clone();
            }

            // If the amount out is 0, it means that there is no liquidity left in the pool or not enough. Abort the simulation
            if swap_res == U256::from(0_u32) {
                warn!("Swap response found 0 for step {:?}", step_type);
                return Ok(Vec::new());
            }

            info!(
                "Path step: {:?} | Step type: {:?} | Pool address: {:?} | Amount in: {:?} | Amount out: {:?}",
                step, step_type, pool_id, input_amount, swap_res
            );

            let path_step = PathStep {
                src_token: token_src.clone(),
                dst_token: token_dst.clone(),
                pool: pool.clone(),
                src_amount: input_amount.clone(),
                dst_amount: swap_res,
                gas_cost_usd: 0,
                step_type,
            };

            // Prepare the input for the next step by using the output of the current step
            input_amount = swap_res;

            path_steps.push(path_step);
        }

        Ok(path_steps)
    }

    pub fn simulate_multiple_paths_v2(
        &self,
        paths: &Arc<Vec<Arc<NewPath>>>,
        amount: U256,
        exact_input: bool,
    ) -> Result<Vec<Vec<PathStep>>> {
        let mut simulated_paths = Vec::new();
        let mut raw_simualted_paths = Vec::new();

        for path in paths.iter() {
            let simulated_path = self.simulate_one_path_v2(path, amount.clone(), exact_input)?;
            if simulated_path.is_empty() {
                continue;
            }

            simulated_paths.push(simulated_path);
            raw_simualted_paths.push(path);
        }

        Ok(simulated_paths)
    }

    pub fn simulate_path_cached(
        &self,
        path: Arc<NewPath>,
        amount: U256,
        index: usize,
    ) -> Vec<PathStep> {
        let path_last_simulation_results = path.last_simulation_results.read();
        let Some(last_simulation_result) = path_last_simulation_results.get(index) else {
            warn!(
                "Cached simulation result not found for path pair: {:?} and {:?}. ",
                path.quote_pair.token0.metadata.token_id, path.quote_pair.token1.metadata.token_id
            );
            return Vec::new();
        };

        let mut path_steps = Vec::new();

        for path in path.token_pairs.iter() {
            // TODO: source and destination amount are same for all steps (improve this)
            let path_step = PathStep {
                src_token: path.token0.clone(),
                dst_token: path.token1.clone(),
                pool: Some(path.pool.clone()),
                src_amount: U256::from(last_simulation_result.input_amount),
                dst_amount: U256::from(last_simulation_result.output_amount),
                gas_cost_usd: 0,
                step_type: path.pool.metadata.step_type.clone(),
            };

            path_steps.push(path_step);
        }

        path_steps
    }

    pub fn simulate_multiple_paths_cached(
        &self,
        paths: Arc<Vec<Arc<NewPath>>>,
        amount: U256,
        exact_input: bool,
    ) -> Vec<Vec<PathStep>> {
        let mut simulated_paths = Vec::new();

        for path in paths.iter() {
            let path_steps = self.simulate_path_cached(path.clone(), amount.clone(), 0);

            if path_steps.is_empty() {
                continue;
            }

            simulated_paths.push(path_steps);
        }

        simulated_paths
    }

    pub fn simulate_one_path(
        &self,
        path: &Vec<PathStep>,
        amount: U256,
        _exact_input: bool,
    ) -> Result<Vec<PathStep>> {
        // let amount = BigUint::from(amount.as_u128());

        let mut path_steps = Vec::new();
        let mut input_amount = amount.clone();

        // Loop on each step of the path
        for step in 0..path.len() {
            // For each step, we get the token src, dst and pool handler so we can simulate the swap
            let token_src = path[step].src_token.clone();
            let token_dst = path[step].dst_token.clone();
            let pool = path[step].pool.clone();
            let mut step_type = path[step].step_type.clone();

            let mut swap_res = U256::from(0_u32);
            let mut pool_id = None;

            if step_type == StepType::Swap || step_type == StepType::XVaultSwap {
                if let Some(pool) = pool.clone() {
                    let pool_curve = pool.curve.read();
                    pool_id = Some(pool.metadata.pool_id.clone());

                    if pool_curve.curve_points_zero_to_one.len() == 0
                        || pool_curve.curve_points_one_to_zero.len() == 0
                    {
                        warn!("Edge Curve not found for pool: {:?}", pool.metadata.pool_id);
                        return Ok(Vec::new());
                    }

                    let zero_for_one =
                        &token_src.metadata.token_id == &pool.metadata.token0.metadata.token_id;

                    swap_res = swap(pool_curve, zero_for_one, input_amount.clone(), true)?;
                }
            } else if step_type == StepType::Wrap || step_type == StepType::Unwrap {
                // if zero_for_one is true, we need to wrap token0 to token1. Otherwise, we need to wrap token1 to token0
                // TODO: This step is different for icon chain so make it more generic

                if pool.is_none() {
                    warn!("Pool is none for step {:?}", step_type);
                    return Ok(Vec::new());
                }
                let pool = pool.clone().unwrap();
                let zero_for_one =
                    &token_src.metadata.token_id == &pool.metadata.token0.metadata.token_id;

                swap_res = input_amount.clone();
                if zero_for_one {
                    step_type = StepType::Wrap;
                } else {
                    step_type = StepType::Unwrap;
                }
            } else {
                swap_res = input_amount.clone();
            }

            // If the amount out is 0, it means that there is no liquidity left in the pool or not enough. Abort the simulation
            if swap_res == U256::from(0_u32) {
                warn!("Swap response found 0 for step {:?}", step_type);
                return Ok(Vec::new());
            }

            info!(
                "Path step: {:?} | Step type: {:?} | Pool address: {:?} | Amount in: {:?} | Amount out: {:?}",
                step, step_type, pool_id, input_amount, swap_res
            );

            let path_step = PathStep {
                src_token: token_src.clone(),
                dst_token: token_dst.clone(),
                pool: pool.clone(),
                src_amount: input_amount.clone(),
                dst_amount: swap_res,
                gas_cost_usd: 0,
                step_type,
            };

            // Prepare the input for the next step by using the output of the current step
            input_amount = swap_res;

            path_steps.push(path_step);
        }

        Ok(path_steps)
    }

    pub fn simulate_multiple_paths(
        &self,
        paths: &Vec<Vec<PathStep>>,
        amount: U256,
        exact_input: bool,
    ) -> Result<Vec<Vec<PathStep>>> {
        let mut simulated_paths = Vec::new();
        let mut raw_simualted_paths = Vec::new();

        for path in paths.iter() {
            let simulated_path = self.simulate_one_path(path, amount.clone(), exact_input)?;
            if simulated_path.is_empty() {
                continue;
            }

            simulated_paths.push(simulated_path);
            raw_simualted_paths.push(path);
        }

        Ok(simulated_paths)
    }

    pub fn find_all_tokens_with_private_liquidity(&self) -> Result<Vec<Arc<TokenState>>> {
        let mut dst_chains_tokens_with_liquidity = Vec::new();
        let dst_chains_tokens = self.system_data.get_hub_tokens()?;

        for token in dst_chains_tokens {
            let private_liquidity = token.private_liquidity.clone();

            // Check if the token has private liquidity
            if private_liquidity.read().amount > 0 {
                dst_chains_tokens_with_liquidity.push(token.clone());
            }
        }

        debug!(
            "Tokens with private liquidity: {:?}",
            dst_chains_tokens_with_liquidity.len()
        );

        Ok(dst_chains_tokens_with_liquidity)
    }

    pub fn find_best_simulated_path(
        &self,
        simulated_paths: Vec<Vec<PathStep>>,
        _exact_input: bool,
    ) -> BestPath {
        let mut best_output_with_gas_fee = U256::from(0_u32);
        let mut best_path = BestPath::default();

        // User has given an exact input amount, so we need to find the path that gives the best output
        for path in simulated_paths {
            if path.is_empty() {
                continue;
            }

            // For each path, we need to compute the total amount of tokens we will get out of the path
            let mut total_cost_usd = 0.0;
            for step in path.iter() {
                total_cost_usd += step.gas_cost_usd as f64;
            }

            // Now that we have total gas cost in USD term, we need to get the total gas cost in output token term
            // So get the output token and its USD Price
            let (output_token, amount_out) = match path.last() {
                Some(step) => (step.dst_token.clone(), step.dst_amount.clone()),
                None => continue,
            };

            let output_token_usd_price = output_token.get_usd_price();
            if output_token_usd_price == 0 {
                continue;
            }

            // Calculate total amount of output tokens in terms of total_cost_usd
            let mut total_cost_output_token = U256::from(0_u128);
            if total_cost_usd > 0.0 {
                let Ok(token_amount) = DeFiCalculator::get_token_amount_from_dollars(
                    total_cost_usd,
                    output_token_usd_price,
                    output_token.metadata.decimals,
                ) else {
                    warn!(
                        "Failed to convert total cost USD to output token amount: {:?}",
                        total_cost_usd
                    );

                    continue;
                };

                total_cost_output_token = token_amount;
            };

            let output_with_gas = if amount_out > total_cost_output_token {
                amount_out.clone() - total_cost_output_token
            } else {
                U256::from(0_u32)
            };

            if output_with_gas > best_output_with_gas_fee {
                best_output_with_gas_fee = output_with_gas.clone();
                best_path = BestPath {
                    input_amount: path[0].src_amount.clone(),
                    output_amount: amount_out.clone(),
                    quote_with_gas_fee: output_with_gas,
                    path,
                }
            }
        }

        best_path
    }
}
