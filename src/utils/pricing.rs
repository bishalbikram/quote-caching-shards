use anyhow::{Result, bail};
use ethnum::U256;

use crate::tokens::token::PRICE_SCALE;

// Helper functions for safe arithmetic
pub trait SafeMath {
    fn safe_mul(&self, other: &Self) -> Result<Self>
    where
        Self: Sized;
    fn safe_div(&self, other: &Self) -> Result<Self>
    where
        Self: Sized;
    fn safe_add(&self, other: &Self) -> Result<Self>
    where
        Self: Sized;
    fn safe_sub(&self, other: &Self) -> Result<Self>
    where
        Self: Sized;
}

impl SafeMath for U256 {
    fn safe_mul(&self, other: &Self) -> Result<Self> {
        self.checked_mul(*other)
            .ok_or_else(|| anyhow::anyhow!("Multiplication overflow"))
    }

    fn safe_div(&self, other: &Self) -> Result<Self> {
        if other.eq(&U256::from(0_u32)) {
            bail!("Division by zero");
        }
        Ok(self / other)
    }

    fn safe_add(&self, other: &Self) -> Result<Self> {
        self.checked_add(*other)
            .ok_or_else(|| anyhow::anyhow!("Addition overflow"))
    }

    fn safe_sub(&self, other: &Self) -> Result<Self> {
        self.checked_sub(*other)
            .ok_or_else(|| anyhow::anyhow!("Subtraction underflow"))
    }
}

pub struct DeFiCalculator;

impl DeFiCalculator {
    /// Get dollar value (scaled) from token amount
    pub fn get_dollar_value_scaled(
        token_amount_raw: U256,
        token_price_scaled: u64,
        decimals: u32,
    ) -> Result<U256> {
        // Returns SCALED dollar value
        let decimals_factor = U256::from(10u128)
            .checked_pow(decimals.into())
            .ok_or(anyhow::anyhow!("Decimals factor overflow"))?;

        let numerator = token_amount_raw.safe_mul(&U256::from(token_price_scaled))?;
        let denominator = decimals_factor;
        numerator.safe_div(&denominator)
    }

    /// Get actual dollar value as floating point
    pub fn get_dollar_value(
        token_amount_raw: U256,
        token_price_scaled: u64,
        decimals: u32,
    ) -> Result<f64> {
        let scaled_value =
            Self::get_dollar_value_scaled(token_amount_raw, token_price_scaled, decimals)?;

        // Convert scaled value to actual dollars
        Ok(scaled_value.as_u128() as f64 / PRICE_SCALE as f64)
    }

    /// Get token amount from dollar value (expecting SCALED input)
    pub fn get_token_amount_from_scaled_dollars(
        dollar_value_scaled: U256,
        token_price_scaled: u64,
        decimals: u32,
    ) -> Result<U256> {
        if token_price_scaled == 0 {
            bail!("Token price cannot be zero");
        }

        let decimals_factor = U256::from(10u128)
            .checked_pow(decimals.into())
            .ok_or(anyhow::anyhow!("Decimals factor overflow"))?;

        let numerator = dollar_value_scaled.safe_mul(&decimals_factor)?;
        numerator.safe_div(&U256::from(token_price_scaled))
    }

    /// Get token amount from actual dollar value (NOT scaled)
    pub fn get_token_amount_from_dollars(
        actual_dollars: f64,
        token_price_scaled: u64,
        decimals: u32,
    ) -> Result<U256> {
        if actual_dollars < 0.0 {
            bail!("Dollar value cannot be negative");
        }

        // Convert actual dollars to scaled
        let dollar_value_scaled = U256::from((actual_dollars * PRICE_SCALE as f64) as u128);
        Self::get_token_amount_from_scaled_dollars(
            dollar_value_scaled,
            token_price_scaled,
            decimals,
        )
    }
}
