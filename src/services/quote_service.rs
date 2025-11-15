use anyhow::Result;
use ethnum::U256;
use tracing::{debug, info};

use std::sync::Arc;

use crate::{
    error::QuoteServiceError,
    graph::{graph::GraphBuilder, types::PathStep},
    pool::StepType,
    tokens::token::{TokenId, TokenState},
    types::quote::{QuoteRequest, QuoteResponse},
    utils::pricing::DeFiCalculator,
};

#[derive(Debug)]
pub enum QuoteError {
    NotEnoughPrivateLiquidity,
}

pub struct QuoteService {
    pub graph_builder: Arc<GraphBuilder>,
}

impl QuoteService {
    pub fn new(graph_builder: Arc<GraphBuilder>) -> Self {
        Self { graph_builder }
    }

    pub fn get_quote_cached(
        &self,
        amount: U256,
        token_src: &Arc<TokenState>,
        token_dst: &Arc<TokenState>,
    ) -> Result<QuoteResponse, QuoteError> {
        info!(
            "Finding quote between tokens: {:?} and {:?}",
            token_src.metadata.token_id, token_dst.metadata.token_id
        );

        // Here, we are going to find all the bests paths from tokens we have private liquidity to the destination token
        let (best_paths_deliver_funds, dst_chain_tokens_with_liquidity) =
            self.cached_get_best_paths_steps_to_destination_token(amount, &token_src, &token_dst);

        debug!(
            "STEP 2: Best paths {:?} found to deliver user funds",
            best_paths_deliver_funds.len()
        );

        // Here, we are going to find all the bests paths from the source token to all the private liquidity tokens
        // This function also merge each path found in the previous step to paths found in this step
        let best_paths_merged = self.cached_get_best_paths_steps_to_private_liquidity(
            amount,
            &token_src,
            best_paths_deliver_funds,
            dst_chain_tokens_with_liquidity,
        );

        debug!(
            "STEP 3: Best paths {:?} found to go to private liquidity",
            best_paths_merged.len()
        );

        if best_paths_merged.len() == 0 {
            return Err(QuoteError::NotEnoughPrivateLiquidity);
        }

        // No here, we have all the possible best paths. We need to simulate them with real amounts
        // For getting real quotes including gas and bridge fees, so we can decide which of these paths is truely the best one
        let simulated_paths = self
            .graph_builder
            .simulate_multiple_paths(&best_paths_merged, amount, true)
            .unwrap();

        let best_path = self
            .graph_builder
            .find_best_simulated_path(simulated_paths, true);

        // Log best path steps
        for (step_index, step) in best_path.path.iter().enumerate() {
            let mut pool_id = None;
            if step.pool.is_some() {
                let pool = step.pool.as_ref().unwrap();
                pool_id = Some(pool.metadata.pool_id.clone());
            }

            info!(
                "Step index: {:?} | Step type: {:?} | Pool address: {:?} | Amount in: {:?} | Amount out: {:?}",
                step_index, step.step_type, pool_id, step.src_amount, step.dst_amount
            );
        }

        let mut output_amount_dollar_value = 0.0;
        if best_path.output_amount >= 0 {
            output_amount_dollar_value = DeFiCalculator::get_dollar_value(
                best_path.output_amount,
                token_dst.get_usd_price(),
                token_dst.metadata.decimals,
            )
            .unwrap();
        }

        let input_amount_dollar_value = DeFiCalculator::get_dollar_value(
            best_path.input_amount,
            token_src.get_usd_price(),
            token_src.metadata.decimals,
        )
        .unwrap();

        info!(
            "Input amount dollar value: {:?} | Output amount dollar value: {:?}",
            input_amount_dollar_value, output_amount_dollar_value
        );

        Ok(QuoteResponse::new(
            best_path.input_amount.to_string(),
            best_path.quote_with_gas_fee.to_string(),
        ))
    }

    pub fn get_quote(
        &self,
        quote_request: QuoteRequest,
    ) -> Result<QuoteResponse, QuoteServiceError> {
        let amount = U256::from_str_radix(&quote_request.amount, 10).unwrap();

        // Validate quote type
        let quote_type = match quote_request.quote_type.as_str() {
            "exact_in" => true,
            "exact_out" => false,
            _ => return Err(QuoteServiceError::InvalidQuoteType),
        };

        // Here, we validate that we know the tokens asked by the user
        let Ok((token_src, token_dst)) =
            self.validate_tokens(&quote_request.token_src, &quote_request.token_dst)
        else {
            return Err(QuoteServiceError::InvalidTokens(
                quote_request.token_src,
                quote_request.token_dst,
            ));
        };

        debug!("STEP 1: Tokens validated successfully");

        // Here, we are going to find all the bests paths from tokens we have private liquidity to the destination token
        let Ok((best_paths_deliver_funds, dst_chain_tokens_with_liquidity)) = self
            .get_best_paths_steps_to_destination_token(amount, quote_type, &token_src, &token_dst)
        else {
            return Err(QuoteServiceError::PathsNotFound(
                quote_request.token_src,
                quote_request.token_dst,
            ));
        };

        info!(
            "STEP 2: Best paths {:?} found to deliver user funds",
            best_paths_deliver_funds.len()
        );

        // Here, we are going to find all the bests paths from the source token to all the private liquidity tokens
        // This function also merge each path found in the previous step to paths found in this step
        let best_paths_merged = self
            .get_best_paths_steps_to_private_liquidity(
                amount,
                quote_type,
                &token_src,
                &token_dst,
                best_paths_deliver_funds,
                dst_chain_tokens_with_liquidity,
            )
            .unwrap();

        info!(
            "STEP 3: Best paths {:?} found to go to private liquidity",
            best_paths_merged.len()
        );

        if best_paths_merged.len() == 0 {
            return Err(QuoteServiceError::PathsNotFound(
                quote_request.token_src,
                quote_request.token_dst,
            ));
        }

        // No here, we have all the possible best paths. We need to simulate them with real amounts
        // For getting real quotes including gas and bridge fees, so we can decide which of these paths is truely the best one
        let simulated_paths = self
            .graph_builder
            .simulate_multiple_paths(&best_paths_merged, amount, quote_type)
            .unwrap();

        let best_path = self
            .graph_builder
            .find_best_simulated_path(simulated_paths, quote_type);

        if best_path.input_amount == U256::from(0_u32)
            || best_path.output_amount == U256::from(0_u32)
        {
            return Err(QuoteServiceError::PathsNotFound(
                quote_request.token_src,
                quote_request.token_dst,
            ));
        };

        // Log best path steps
        for (step_index, step) in best_path.path.iter().enumerate() {
            let mut pool_id = None;
            if step.pool.is_some() {
                let pool = step.pool.as_ref().unwrap();
                pool_id = Some(pool.metadata.pool_id.clone());
            }

            info!(
                "Step index: {:?} | Step type: {:?} | Pool address: {:?} | Amount in: {:?} | Amount out: {:?}",
                step_index, step.step_type, pool_id, step.src_amount, step.dst_amount
            );
        }

        Ok(QuoteResponse::new(
            best_path.input_amount.to_string(),
            best_path.quote_with_gas_fee.to_string(),
        ))
    }

    pub fn get_best_paths_steps_to_destination_token(
        &self,
        amount: U256,
        exact_input: bool,
        token_src: &Arc<TokenState>,
        token_dst: &Arc<TokenState>,
    ) -> Result<(Vec<Vec<PathStep>>, Vec<Arc<TokenState>>), QuoteServiceError> {
        // Here, we need to find the best path from private liquidity token to the destination token
        let mut best_paths_steps = Vec::new();

        // Find all the tokens on destination chain that have private liquidity
        let mut dst_chains_tokens_with_liquidity = self
            .graph_builder
            .find_all_tokens_with_private_liquidity()
            .unwrap();

        // We do not have any private liquidity on the destination chain, so we can stop here
        if dst_chains_tokens_with_liquidity.len() == 0 {
            return Ok((best_paths_steps, dst_chains_tokens_with_liquidity));
        }

        // First, get the dollar value of input and output tokens
        let input_token_dollar_value = DeFiCalculator::get_dollar_value(
            amount,
            token_src.get_usd_price(),
            token_src.metadata.decimals,
        )
        .unwrap();
        let output_token_dollar_value = DeFiCalculator::get_dollar_value(
            amount,
            token_dst.get_usd_price(),
            token_dst.metadata.decimals,
        )
        .unwrap();

        debug!(
            "Dollar value of input token: {:?} and output token: {:?}",
            input_token_dollar_value, output_token_dollar_value
        );

        let mut tokens_to_remove = Vec::new();

        // Here, we check if we have enough private liquidity to send the amount of tokens asked by the user
        if exact_input {
            for (i, token) in dst_chains_tokens_with_liquidity.iter().enumerate() {
                if token.get_usd_price() == 0 {
                    info!(
                        "Token {:?} has a usd price of 0, skipping",
                        token.metadata.token_id
                    );
                    continue;
                }

                // For every token with private liquidity, compute an estimation of the number of token we are going to send to the user
                let output_token_needed_amount = DeFiCalculator::get_token_amount_from_dollars(
                    input_token_dollar_value,
                    token.get_usd_price(),
                    token.metadata.decimals,
                )
                .unwrap();

                // Check if we have enough private liquidity to send the output token to the user
                // If not, remove the token from the list

                let private_liquidity = token.private_liquidity.read();
                if private_liquidity.amount < output_token_needed_amount.as_u128() {
                    tokens_to_remove.push(i);
                }

                info!(
                    "Output token needed amount: {:?} | Liquidity token: {:?} | Private liquidity: {:?}",
                    output_token_needed_amount, token.metadata.token_id, private_liquidity.amount
                );
            }
        } else {
            for (i, token) in dst_chains_tokens_with_liquidity.iter().enumerate() {
                if token.get_usd_price() == 0 {
                    info!(
                        "Token {:?} has a usd price of 0, skipping",
                        token.metadata.token_id
                    );
                    continue;
                }

                // For every token with private liquidity, compute an estimation of the number of token we are going to send to the user
                let input_token_needed_amount = DeFiCalculator::get_token_amount_from_dollars(
                    output_token_dollar_value,
                    token.get_usd_price(),
                    token.metadata.decimals,
                )
                .unwrap();

                // Check if we have enough private liquidity to send the output token to the user
                // If not, remove the token from the list
                let private_liquidity = token.private_liquidity.read();
                if private_liquidity.amount < input_token_needed_amount.as_u128() {
                    tokens_to_remove.push(i);
                }
            }
        }

        // Filter the tokens that we do not have enough private liquidity
        tokens_to_remove.sort_unstable_by(|a, b| b.cmp(a));
        for i in tokens_to_remove {
            dst_chains_tokens_with_liquidity.remove(i);
        }

        // We do not have enough private liquidity on the destination chain, so we can stop here
        if dst_chains_tokens_with_liquidity.len() == 0 {
            return Err(QuoteServiceError::PathsNotFound(
                token_src.metadata.token_id.token_addr.clone(),
                token_dst.metadata.token_id.token_addr.clone(),
            ));
        }

        let mut tokens_to_remove = Vec::new();

        info!("Path Finding STEP 1: Liquidity Tokens to Destination Token");

        // So here, we found at least one token with enough private liquidity
        // Now, for every token we found, we need to list all the paths from those tokens to the destination token
        for (i, liquidity_token) in dst_chains_tokens_with_liquidity.iter().enumerate() {
            // First, check if the current token is the destination token
            if liquidity_token.metadata.token_id == token_dst.metadata.token_id {
                // In that case, that's easy, just borrow and send the token to the user
                let mut setp_list = Vec::new();

                // Deliver fund to the user
                setp_list.push(PathStep {
                    src_token: token_dst.clone(),
                    dst_token: liquidity_token.clone(),
                    pool: None,
                    src_amount: U256::from(0_u32),
                    dst_amount: U256::from(0_u32),
                    gas_cost_usd: 0,
                    step_type: StepType::DeliverUserFund,
                });

                best_paths_steps.push(setp_list);
                continue;
            } else {
                let mut step_list = Vec::new();

                // Here, we find all the paths from liquidity token to the destination token
                let paths = self
                    .graph_builder
                    .find_all_paths_between_liquidity_tokens(
                        liquidity_token.clone(),
                        token_dst.clone(),
                    )
                    .unwrap();

                if paths.len() > 0 {
                    // So here we have all the paths from the current liquidity token to the destination token
                    // We need to make real swap simulation to check extract only viable paths

                    // Here, we gonna make an exact input simulation
                    let simulated_paths = self
                        .graph_builder
                        .simulate_multiple_paths_v2(&paths, amount, true)
                        .unwrap();

                    // Remove the token from the private liquidity list
                    if simulated_paths.len() == 0 {
                        tokens_to_remove.push(i);
                        continue;
                    }

                    // Find the best path from all the simulated paths
                    let best_simulated_path = self
                        .graph_builder
                        .find_best_simulated_path(simulated_paths, true);

                    for step in best_simulated_path.path {
                        step_list.push(step);
                    }

                    best_paths_steps.push(step_list);
                } else {
                    tokens_to_remove.push(i);
                }
            }
        }

        // Remove in reverse order to avoid index shifting issues
        tokens_to_remove.sort_unstable_by(|a, b| b.cmp(a));
        for i in tokens_to_remove {
            dst_chains_tokens_with_liquidity.remove(i);
        }

        info!(
            "List of tokens with private liquidity: {:?}",
            dst_chains_tokens_with_liquidity.len()
        );

        Ok((best_paths_steps, dst_chains_tokens_with_liquidity))
    }

    pub fn cached_get_best_paths_steps_to_destination_token(
        &self,
        amount: U256,
        token_src: &Arc<TokenState>,
        token_dst: &Arc<TokenState>,
    ) -> (Vec<Vec<PathStep>>, Vec<Arc<TokenState>>) {
        // Here, we need to find the best path from private liquidity token to the destination token
        let mut best_paths_steps = Vec::new();

        // Find all the tokens on destination chain that have private liquidity
        let mut dst_chains_tokens_with_liquidity = self
            .graph_builder
            .find_all_tokens_with_private_liquidity()
            .unwrap();

        // We do not have any private liquidity on the destination chain, so we can stop here
        if dst_chains_tokens_with_liquidity.len() == 0 {
            return (best_paths_steps, dst_chains_tokens_with_liquidity);
        }

        // First, get the dollar value of input and output tokens
        let input_token_dollar_value = DeFiCalculator::get_dollar_value(
            amount,
            token_src.get_usd_price(),
            token_src.metadata.decimals,
        )
        .unwrap();

        debug!("Input token dollar value: {:?}", input_token_dollar_value);

        let mut tokens_to_remove = Vec::new();

        // Here, we check if we have enough private liquidity to send the amount of tokens asked by the user
        for (i, token) in dst_chains_tokens_with_liquidity.iter().enumerate() {
            if token.get_usd_price() == 0 {
                debug!(
                    "Token {:?} has a usd price of 0, skipping",
                    token.metadata.token_id
                );
                continue;
            }

            // For every token with private liquidity, compute an estimation of the number of token we are going to send to the user
            let output_token_needed_amount = DeFiCalculator::get_token_amount_from_dollars(
                input_token_dollar_value,
                token.get_usd_price(),
                token.metadata.decimals,
            )
            .unwrap();

            // Check if we have enough private liquidity to send the output token to the user
            // If not, remove the token from the list
            let private_liquidity = token.private_liquidity.read();
            if private_liquidity.amount < output_token_needed_amount.as_u128() {
                tokens_to_remove.push(i);
            }

            debug!(
                "Output token needed amount: {:?} | Liquidity token: {:?} | Private liquidity: {:?}",
                output_token_needed_amount, token.metadata.token_id, private_liquidity.amount
            );
        }

        // Filter the tokens that we do not have enough private liquidity
        tokens_to_remove.sort_unstable_by(|a, b| b.cmp(a));
        for i in tokens_to_remove {
            dst_chains_tokens_with_liquidity.remove(i);
        }

        // We do not have enough private liquidity on the destination chain, so we can stop here
        if dst_chains_tokens_with_liquidity.len() == 0 {
            return (best_paths_steps, dst_chains_tokens_with_liquidity);
        }

        let mut tokens_to_remove = Vec::new();

        info!("Path Finding STEP 1: Liquidity Tokens to Destination Token");

        // So here, we found at least one token with enough private liquidity
        // Now, for every token we found, we need to list all the paths from those tokens to the destination token
        for (i, liquidity_token) in dst_chains_tokens_with_liquidity.iter().enumerate() {
            // First, check if the current token is the destination token
            if liquidity_token.metadata.token_id == token_dst.metadata.token_id {
                // In that case, that's easy, just borrow and send the token to the user
                let mut setp_list = Vec::new();

                // Deliver fund to the user
                setp_list.push(PathStep {
                    src_token: token_dst.clone(),
                    dst_token: liquidity_token.clone(),
                    pool: None,
                    src_amount: U256::from(0_u32),
                    dst_amount: U256::from(0_u32),
                    gas_cost_usd: 0,
                    step_type: StepType::DeliverUserFund,
                });

                best_paths_steps.push(setp_list);
                continue;
            } else {
                let mut step_list = Vec::new();

                // Here, we find all the paths from liquidity token to the destination token
                let paths = self
                    .graph_builder
                    .find_all_paths_between_liquidity_tokens(
                        liquidity_token.clone(),
                        token_dst.clone(),
                    )
                    .unwrap();

                if paths.len() > 0 {
                    // So here we have all the paths from the current liquidity token to the destination token
                    // We need to make real swap simulation to check extract only viable paths

                    // Here, we gonna make an exact input simulation
                    let simulated_paths = self
                        .graph_builder
                        .simulate_multiple_paths_cached(paths, amount, true);

                    // Remove the token from the private liquidity list
                    if simulated_paths.len() == 0 {
                        tokens_to_remove.push(i);
                        continue;
                    }

                    // Find the best path from all the simulated paths
                    let best_simulated_path = self
                        .graph_builder
                        .find_best_simulated_path(simulated_paths, true);

                    for step in best_simulated_path.path {
                        step_list.push(step);
                    }

                    best_paths_steps.push(step_list);
                } else {
                    tokens_to_remove.push(i);
                }
            }
        }

        // Remove in reverse order to avoid index shifting issues
        tokens_to_remove.sort_unstable_by(|a, b| b.cmp(a));
        for i in tokens_to_remove {
            dst_chains_tokens_with_liquidity.remove(i);
        }

        info!(
            "List of tokens with private liquidity: {:?}",
            dst_chains_tokens_with_liquidity.len()
        );

        (best_paths_steps, dst_chains_tokens_with_liquidity)
    }

    pub fn get_best_paths_steps_to_private_liquidity(
        &self,
        amount: U256,
        exact_input: bool,
        token_src: &Arc<TokenState>,
        token_dst: &Arc<TokenState>,
        best_paths_steps_deliver_fund: Vec<Vec<PathStep>>,
        dst_chain_tokens_with_liquidity: Vec<Arc<TokenState>>,
    ) -> Result<Vec<Vec<PathStep>>> {
        // Here, we need to find the best paths from the source token to the private liquidity token
        let mut best_paths_steps = Vec::new();
        let mut liquidity_token_index = 0;

        for liquidity_token in dst_chain_tokens_with_liquidity {
            // Find all the possible paths between the source token and the liquidity token
            let paths = self
                .graph_builder
                .find_all_paths_between_source_token(token_src.clone(), liquidity_token.clone())?;

            let mut simulation_amount = amount;

            if paths.len() > 0 {
                if !exact_input {
                    let output_token_dollar_value = DeFiCalculator::get_dollar_value(
                        simulation_amount,
                        token_dst.get_usd_price(),
                        token_dst.metadata.decimals,
                    )
                    .unwrap();

                    simulation_amount = DeFiCalculator::get_token_amount_from_dollars(
                        output_token_dollar_value,
                        liquidity_token.get_usd_price(),
                        liquidity_token.metadata.decimals,
                    )
                    .unwrap()
                }

                // From all the paths found, simulate them so we know which paths are viable
                let simulated_paths = self.graph_builder.simulate_multiple_paths_v2(
                    &paths,
                    simulation_amount,
                    true,
                )?;

                if simulated_paths.len() == 0 {
                    info!("No simulated paths found in second step!");
                    liquidity_token_index += 1;
                    continue;
                }

                // Find the best path from all the simulated paths
                let best_simulated_path = self
                    .graph_builder
                    .find_best_simulated_path(simulated_paths, true);

                if best_simulated_path.path.len() == 0 {
                    info!("Best simulated path is empty!");
                    liquidity_token_index += 1;
                    continue;
                }

                // Now, merge this stepList with the corresponding Step 1 Step list
                let mut merged_step_list = Vec::new();

                for step in best_simulated_path.path.iter() {
                    merged_step_list.push(PathStep {
                        src_token: step.src_token.clone(),
                        dst_token: step.dst_token.clone(),
                        pool: step.pool.clone(),
                        src_amount: step.src_amount.clone(),
                        dst_amount: step.dst_amount.clone(),
                        gas_cost_usd: step.gas_cost_usd,
                        step_type: step.step_type.clone(),
                    });
                }

                for step in best_paths_steps_deliver_fund[liquidity_token_index].iter() {
                    merged_step_list.push(PathStep {
                        src_token: step.src_token.clone(),
                        dst_token: step.dst_token.clone(),
                        pool: step.pool.clone(),
                        src_amount: step.src_amount.clone(),
                        dst_amount: step.dst_amount.clone(),
                        gas_cost_usd: step.gas_cost_usd,
                        step_type: step.step_type.clone(),
                    });
                }

                best_paths_steps.push(merged_step_list);
            } else if token_src.metadata.token_id == liquidity_token.metadata.token_id {
                let mut merged_step_list = Vec::new();

                for step in best_paths_steps_deliver_fund[liquidity_token_index].iter() {
                    merged_step_list.push(PathStep {
                        src_token: step.src_token.clone(),
                        dst_token: step.dst_token.clone(),
                        pool: step.pool.clone(),
                        src_amount: step.src_amount.clone(),
                        dst_amount: step.dst_amount.clone(),
                        gas_cost_usd: step.gas_cost_usd,
                        step_type: step.step_type.clone(),
                    });
                }

                best_paths_steps.push(merged_step_list);
            }

            liquidity_token_index += 1;
        }

        Ok(best_paths_steps)
    }

    pub fn cached_get_best_paths_steps_to_private_liquidity(
        &self,
        amount: U256,
        token_src: &Arc<TokenState>,
        best_paths_steps_deliver_fund: Vec<Vec<PathStep>>,
        dst_chain_tokens_with_liquidity: Vec<Arc<TokenState>>,
    ) -> Vec<Vec<PathStep>> {
        // Here, we need to find the best paths from the source token to the private liquidity token
        let mut best_paths_steps = Vec::new();
        let mut liquidity_token_index = 0;

        for liquidity_token in dst_chain_tokens_with_liquidity {
            // Find all the possible paths between the source token and the liquidity token
            let Ok(paths) = self
                .graph_builder
                .find_all_paths_between_source_token(token_src.clone(), liquidity_token.clone())
            else {
                continue;
            };

            if paths.len() > 0 {
                // From all the paths found, simulate them so we know which paths are viable
                let simulated_paths = self
                    .graph_builder
                    .simulate_multiple_paths_cached(paths, amount, true);

                if simulated_paths.len() == 0 {
                    info!("No simulated paths found in second step!");

                    liquidity_token_index += 1;
                    continue;
                }

                // Find the best path from all the simulated paths
                let best_simulated_path = self
                    .graph_builder
                    .find_best_simulated_path(simulated_paths, true);

                if best_simulated_path.path.len() == 0 {
                    info!("Best simulated path is empty!");

                    liquidity_token_index += 1;
                    continue;
                }

                // Now, merge this stepList with the corresponding Step 1 Step list
                let mut merged_step_list = Vec::new();

                for step in best_simulated_path.path.iter() {
                    merged_step_list.push(PathStep {
                        src_token: step.src_token.clone(),
                        dst_token: step.dst_token.clone(),
                        pool: step.pool.clone(),
                        src_amount: step.src_amount.clone(),
                        dst_amount: step.dst_amount.clone(),
                        gas_cost_usd: step.gas_cost_usd,
                        step_type: step.step_type.clone(),
                    });
                }

                for step in best_paths_steps_deliver_fund[liquidity_token_index].iter() {
                    merged_step_list.push(PathStep {
                        src_token: step.src_token.clone(),
                        dst_token: step.dst_token.clone(),
                        pool: step.pool.clone(),
                        src_amount: step.src_amount.clone(),
                        dst_amount: step.dst_amount.clone(),
                        gas_cost_usd: step.gas_cost_usd,
                        step_type: step.step_type.clone(),
                    });
                }

                best_paths_steps.push(merged_step_list);
            } else if token_src.metadata.token_id == liquidity_token.metadata.token_id {
                let mut merged_step_list = Vec::new();

                for step in best_paths_steps_deliver_fund[liquidity_token_index].iter() {
                    merged_step_list.push(PathStep {
                        src_token: step.src_token.clone(),
                        dst_token: step.dst_token.clone(),
                        pool: step.pool.clone(),
                        src_amount: step.src_amount.clone(),
                        dst_amount: step.dst_amount.clone(),
                        gas_cost_usd: step.gas_cost_usd,
                        step_type: step.step_type.clone(),
                    });
                }

                best_paths_steps.push(merged_step_list);
            }

            liquidity_token_index += 1;
        }

        best_paths_steps
    }

    pub fn validate_tokens(
        &self,
        token_src: &String,
        token_dst: &String,
    ) -> Result<(Arc<TokenState>, Arc<TokenState>)> {
        // Here, we validate that we know the tokens asked by the user
        let token_id_src = TokenId::new("146".to_string(), token_src.to_lowercase().clone());
        let token_id_dst = TokenId::new("146".to_string(), token_dst.to_lowercase().clone());

        let token_src = self.graph_builder.system_data.tokens.get(&token_id_src);
        let token_dst = self.graph_builder.system_data.tokens.get(&token_id_dst);

        if token_src.is_none() || token_dst.is_none() {
            return Err(anyhow::anyhow!(
                "One of the following tokens is not compatible with the quote service: {:?}, {:?}",
                token_id_src,
                token_id_dst
            ));
        }

        let token_src = token_src.unwrap().value().clone();
        let token_dst = token_dst.unwrap().value().clone();

        Ok((token_src, token_dst))
    }
}
