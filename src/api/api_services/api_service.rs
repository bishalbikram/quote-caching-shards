use anyhow::Result;
use axum::{Json, Router, extract::State, routing::post};
use ethnum::U256;
use serde_json::{Value, json};
use tokio::task::JoinHandle;
use tracing::{info, warn};

use std::{net::SocketAddr, sync::Arc};

use crate::{
    pool::PoolId,
    services::quote_service::QuoteService,
    simulate::swap,
    types::quote::{QuoteRequest, SimulateSwapRequest},
    utils::pricing::DeFiCalculator,
};

pub struct APIService {
    pub quote_service: Arc<QuoteService>,
}

impl APIService {
    pub fn new(quote_service: Arc<QuoteService>) -> Self {
        Self { quote_service }
    }

    pub fn start_service(&self) -> Result<JoinHandle<()>> {
        let api_address = "[::1]:9000".parse::<SocketAddr>()?;

        // Setup API routes
        let router = self.setup_routes()?;

        // Start API service
        let handle = tokio::spawn(async move {
            let listener = tokio::net::TcpListener::bind(api_address)
                .await
                .expect("Failed to bind API address");
            let service = axum::serve(listener, router).await;

            if let Err(err) = service {
                warn!("Error starting API service: {:?}", err);
            }
        });

        info!("API service listening on {}", api_address);

        Ok(handle)
    }

    pub fn setup_routes(&self) -> Result<Router> {
        let app = Router::new()
            .route("/quote", post(get_quote))
            .route("/simulate_swap", post(simulate_swap))
            .with_state(self.quote_service.clone());

        Ok(app)
    }
}

async fn get_quote(
    State(quote_service): State<Arc<QuoteService>>,
    Json(quote_request): Json<QuoteRequest>,
) -> Json<Value> {
    // Here, we validate that we know the tokens asked by the user
    let Ok((token_src, token_dst)) =
        quote_service.validate_tokens(&quote_request.token_src, &quote_request.token_dst)
    else {
        return Json(
            json!({"error": format!("One of the following tokens is not compatible with the quote service: {:?}, {:?}", quote_request.token_src, quote_request.token_dst)}),
        );
    };

    let Ok(quote_res) = quote_service.get_quote(quote_request) else {
        return Json(json!({"error": "Failed to get quote"}));
    };

    let input_amount_dollar_value = DeFiCalculator::get_dollar_value(
        U256::from_str_radix(&quote_res.input_amount, 10).unwrap(),
        token_src.get_usd_price(),
        token_src.metadata.decimals,
    )
    .unwrap();
    let output_amount_dollar_value = DeFiCalculator::get_dollar_value(
        U256::from_str_radix(&quote_res.output_amount, 10).unwrap(),
        token_dst.get_usd_price(),
        token_dst.metadata.decimals,
    )
    .unwrap();

    Json(json!({
        "quoted_amount": quote_res.output_amount,
        "input_amount_dollar_value": input_amount_dollar_value.to_string(),
        "output_amount_dollar_value": output_amount_dollar_value.to_string(),
    }))
}

async fn simulate_swap(
    State(quote_service): State<Arc<QuoteService>>,
    Json(quote_request): Json<SimulateSwapRequest>,
) -> Json<Value> {
    let zero_for_one = quote_request.zero_for_one.parse::<bool>().unwrap();
    let amount = U256::from_str_radix(&quote_request.amount, 10).unwrap();

    let pool_addr = PoolId::new(
        quote_request.chain_id.clone(),
        quote_request.pool_addr.clone(),
    );

    let pool = quote_service
        .graph_builder
        .system_data
        .pools
        .get(&pool_addr);

    if pool.is_none() {
        return Json(json!({"error": "Pool not found"}));
    }

    let pool = pool.unwrap();
    let pool_curve = pool.curve.read();
    let swap_res = swap(pool_curve, zero_for_one, amount, true).unwrap();

    let res = json!({
        "amount_out":swap_res.to_string(),
        "amount_in": amount.to_string(),
    });

    Json(res)
}
