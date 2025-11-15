use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct QuoteRequest {
    pub token_src: String,
    pub token_dst: String,
    pub amount: String,
    pub quote_type: String,
}

#[derive(Debug, Clone)]
pub struct QuoteResponse {
    pub input_amount: String,
    pub output_amount: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct SimulateSwapRequest {
    pub zero_for_one: String,
    pub amount: String,
    pub pool_addr: String,
    pub chain_id: String,
}

impl QuoteResponse {
    pub fn new(input_amount: String, output_amount: String) -> Self {
        Self {
            input_amount,
            output_amount,
        }
    }
}
