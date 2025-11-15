use anyhow::Result;
use ethnum::{U256, uint};
use once_cell::sync::Lazy;
use tokio::time::Instant;
use tracing::{info, warn};

use std::sync::Arc;

use crate::{
    nats_client::NatsClient,
    services::quote_service::QuoteService,
    system_data::DeFiSystemData,
    tokens::token::TokenState,
    types::simulation::{Simulation, SimulationData},
    utils::{get_current_time, pricing::DeFiCalculator},
};

pub struct QuoteComputation {
    pub system_data: Arc<DeFiSystemData>,
    pub quote_service: Arc<QuoteService>,
    pub nats_client: Arc<NatsClient>,
}

impl QuoteComputation {
    /// Create a new instance of the QuoteComputation
    pub fn new(quote_service: Arc<QuoteService>, nats_client: Arc<NatsClient>) -> Self {
        Self {
            system_data: quote_service.graph_builder.system_data.clone(),
            quote_service,
            nats_client,
        }
    }

    /// Access the 77 dollar amounts for quote simulation (initialized once)
    pub fn simulation_amounts(&self) -> &'static [U256] {
        &SIMULATION_DOLLAR_AMOUNTS
    }

    // pub fn simulate_hub_pair(
    //     &self,
    //     src_token: &Arc<TokenState>,
    //     dst_token: &Arc<TokenState>,
    // ) -> Result<SimulationData> {
    //     let mut simulation_results = Vec::new();

    //     for amount in self.simulation_amounts().iter() {
    //         let simulation_amount = get_token_amount_from_dollar_value(
    //             *amount,
    //             src_token.get_usd_price() as u128,
    //             src_token.metadata.decimals as u32,
    //         )
    //         .to_u128()
    //         .unwrap();

    //         let res = self.quote_service.get_quote_amount(
    //             true,
    //             simulation_amount,
    //             &src_token,
    //             &dst_token,
    //         );

    //         match res {
    //             Ok((quote_with_gas_fee, input_amount_dollar_value, output_amount_dollar_value)) => {
    //                 let simulation = Simulation {
    //                     input: simulation_amount,
    //                     output: quote_with_gas_fee.to_u128().unwrap(),
    //                     path_index: 0,
    //                 };

    //                 simulation_results.push(simulation);
    //                 info!(
    //                     "Simulation amount: {:?} | Quote with gas fee: {:?} | Input amount dollar value: {:?} | Output amount dollar value: {:?}",
    //                     simulation_amount,
    //                     quote_with_gas_fee,
    //                     input_amount_dollar_value,
    //                     output_amount_dollar_value
    //                 );
    //             }
    //             Err(e) => {
    //                 info!(
    //                     "Error simulating hub pair between {:?}: {:?}: {:?}",
    //                     src_token.metadata.token_id.token_addr,
    //                     dst_token.metadata.token_id.token_addr,
    //                     e
    //                 );
    //             }
    //         }
    //     }

    //     let simulation_data = SimulationData {
    //         token_0: src_token.metadata.token_id.token_addr.clone(),
    //         token_1: dst_token.metadata.token_id.token_addr.clone(),
    //         paths: vec![vec!["no path".to_string()]],
    //         token0_token1: simulation_results,
    //         timestamp: get_current_time().unwrap() as u128,
    //     };

    //     Ok(simulation_data)
    // }

    // pub async fn simulate_hub_pairs(&self) -> Result<()> {
    //     // Get a list of all the Hub Tokens
    //     let tokens = self.system_data.get_hub_tokens()?;

    //     // TODO: Remove after we have stable curve updates for all tokens
    //     let tokens_addresses = vec![
    //         "0x08d5cf039de35627fd5c0f48b8af4a1647a462e8",
    //         "0xfb0acb1b2720b620935f50a6dd3f7fea52b2fcbe",
    //         "0x57fc2ac5701e463ae261adbd6c99fbeb48ce5293",
    //         "0x419ca9054e44e94ceab52846ecdc3997439bbca6",
    //         "0x96fc8540736f1598b7e235e6de8814062b3b5d3b",
    //         "0xabbb91c0617090f0028bdc27597cd0d038f3a833",
    //         "0x40cd41b35db9e5109ae7e54b44de8625db320e6b",
    //         "0xbdf1f453fcb61424011bbddcb96cfdb30f3fe876",
    //         "0xdb7bda65c3a1c51d64dc4444e418684677334109",
    //         "0x3c0a80c6a1110fc80309382b3989ec626c135ee9",
    //         "0xdcd9578b51ef55239b6e68629d822a8d97c95b86",
    //         "0xd32e524da9d64db4c37a50f1ee197b591e97dc05",
    //         "0x4effb5813271699683c25c734f4dabc45b363709",
    //         "0xd8a24c71fea5bb81c66c01e532de7d9b11e13905",
    //         "0x9d58508ad10d34048a11640735ca5075bba07b35",
    //         "0x2d5a7837d68b0c2cc4b14c2af2a1f0ef420dddc5",
    //         "0x13b70564b1ec12876b20fab5d1bb630311312f4f",
    //     ];

    //     let mut total_pairs = 0;
    //     let instant_start = Instant::now();

    //     info!("Simulating hub pairs between {:?} tokens", tokens.len());

    //     for i in 0..tokens_addresses.len() {
    //         for j in 0..tokens_addresses.len() {
    //             if i == j {
    //                 continue; // skip self-to-self
    //             }

    //             total_pairs += 1;

    //             let token0 = &tokens[i];
    //             let token1 = &tokens[j];

    //             let res = self.simulate_hub_pair(token0, token1);

    //             match res {
    //                 Ok(simulation_data) => {
    //                     if let Err(e) = self
    //                         .nats_client
    //                         .publish_simulation_data(&simulation_data)
    //                         .await
    //                     {
    //                         warn!(
    //                             "Failed to publish simulation data for {} -> {}: {:?}",
    //                             simulation_data.token_0, simulation_data.token_1, e
    //                         );
    //                         continue;
    //                     }
    //                 }
    //                 Err(e) => {
    //                     warn!(
    //                         "Error simulating hub pair between {:?}: {:?} Error: {:?}",
    //                         token0.metadata.token_id.token_addr,
    //                         token1.metadata.token_id.token_addr,
    //                         e
    //                     );
    //                     continue;
    //                 }
    //             }
    //             info!(
    //                 "Successfully simulated hub pair between {:?}: {:?}",
    //                 token0.metadata.token_id.token_addr, token1.metadata.token_id.token_addr
    //             );
    //         }
    //     }

    //     info!("Successfully simulated {:?} hub pairs", total_pairs);
    //     info!(
    //         "Time taken to simulate hub pairs: {:?}",
    //         instant_start.elapsed()
    //     );

    //     Ok(())
    // }
}

/// Simulation dollar amounts scaled by 10^6
/// Dollar value from $0.1 to $100,000
pub static SIMULATION_DOLLAR_AMOUNTS: Lazy<Vec<U256>> = Lazy::new(|| {
    vec![
        uint!("100000"),
        uint!("1000000"),
        uint!("2000000"),
        uint!("3000000"),
        uint!("4000000"),
        uint!("5000000"),
        uint!("6000000"),
        uint!("7000000"),
        uint!("8000000"),
        uint!("9000000"),
        uint!("10000000"),
        uint!("12000000"),
        uint!("14000000"),
        uint!("16000000"),
        uint!("19000000"),
        uint!("21000000"),
        uint!("25000000"),
        uint!("28000000"),
        uint!("33000000"),
        uint!("38000000"),
        uint!("43000000"),
        uint!("50000000"),
        uint!("57000000"),
        uint!("66000000"),
        uint!("75000000"),
        uint!("87000000"),
        uint!("100000000"),
        // uint!("114000000"),
        // uint!("131000000"),
        // uint!("151000000"),
        // uint!("173000000"),
        // uint!("199000000"),
        // uint!("229000000"),
        // uint!("263000000"),
        // uint!("301000000"),
        // uint!("346000000"),
        // uint!("398000000"),
        // uint!("457000000"),
        // uint!("524000000"),
        // uint!("602000000"),
        // uint!("691000000"),
        // uint!("794000000"),
        // uint!("912000000"),
        // uint!("1047000000"),
        // uint!("1202000000"),
        // uint!("1380000000"),
        // uint!("1584000000"),
        // uint!("1819000000"),
        // uint!("2089000000"),
        // uint!("2398000000"),
        // uint!("2754000000"),
        // uint!("3162000000"),
        // uint!("3630000000"),
        // uint!("4168000000"),
        // uint!("4786000000"),
        // uint!("5495000000"),
        // uint!("6309000000"),
        // uint!("7244000000"),
        // uint!("8317000000"),
        // uint!("9549000000"),
        // uint!("10964000000"),
        // uint!("12589000000"),
        // uint!("14454000000"),
        // uint!("16595000000"),
        // uint!("19054000000"),
        // uint!("21877000000"),
        // uint!("25118000000"),
        // uint!("28840000000"),
        // uint!("33113000000"),
        // uint!("38018000000"),
        // uint!("43651000000"),
        // uint!("50118000000"),
        // uint!("57543000000"),
        // uint!("66069000000"),
        // uint!("75857000000"),
        // uint!("87096000000"),
        // uint!("100000000000"),
    ]
});
