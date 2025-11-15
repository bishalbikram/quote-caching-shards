use anyhow::Result;
use ethnum::U256;
use tracing::{debug, info, warn};

use std::sync::Arc;

use crate::api::api_services::quote_computation::SIMULATION_DOLLAR_AMOUNTS;
use crate::graph::types::{NewPath, SimulationResult};
use crate::pool::StepType;
use crate::simulate::swap;
use crate::utils::pricing::DeFiCalculator;

pub struct SimulationService {}

impl SimulationService {
    pub fn new() -> Self {
        Self {}
    }

    pub fn simulate_all_paths(&self, paths: Arc<Vec<Arc<NewPath>>>) -> Result<()> {
        for path in paths.iter() {
            self.simulate_one_path(path.clone())?;
        }

        Ok(())
    }

    pub fn simulate_one_path(&self, path: Arc<NewPath>) -> Result<()> {
        let Some(pair) = path.token_pairs.get(0).clone() else {
            return Ok(());
        };

        let mut simulation_results = Vec::new();

        for simulation_amount in SIMULATION_DOLLAR_AMOUNTS.iter() {
            let simulation_amount = DeFiCalculator::get_token_amount_from_scaled_dollars(
                *simulation_amount,
                pair.token0.get_usd_price(),
                pair.token0.metadata.decimals,
            )?;

            let input_amount = simulation_amount;
            let mut output_amount = simulation_amount;

            // Loop on each step of the path
            for step in 0..path.token_pairs.len() {
                let pool = path.token_pairs[step].pool.clone();
                let step_type = path.token_pairs[step].pool.metadata.step_type.clone();
                let zero_for_one = path.token_pairs[step].zero_to_one;

                let swap_res: U256;

                if step_type == StepType::Swap || step_type == StepType::XVaultSwap {
                    let pool_curve = pool.curve.read();

                    if pool_curve.curve_points_zero_to_one.len() == 0
                        || pool_curve.curve_points_one_to_zero.len() == 0
                    {
                        warn!("Edge Curve not found for pool: {:?}", pool.metadata.pool_id);
                        return Ok(());
                    }

                    swap_res = swap(pool_curve, zero_for_one, output_amount.clone(), true)?;
                } else if step_type == StepType::Wrap || step_type == StepType::Unwrap {
                    // TODO: This step is different for icon chain so make it more generic

                    swap_res = output_amount.clone();
                } else {
                    swap_res = output_amount.clone();
                }

                debug!(
                    "Path step: {:?} | Step type: {:?} | Pool address: {:?} | Amount in: {:?} | Amount out: {:?}",
                    step, step_type, pool.metadata.pool_id, output_amount, swap_res
                );

                // Prepare the input for the next step by using the output of the current step
                output_amount = swap_res;
            }

            let result =
                SimulationResult::new(input_amount.as_u128(), output_amount.clone().as_u128());

            info!("Simulation result: {:?}", result);

            simulation_results.push(result);
        }

        // Update the last simulation results with the new simulation results
        let mut path_simulation_results = path.last_simulation_results.write();
        *path_simulation_results = simulation_results;

        Ok(())
    }
}
