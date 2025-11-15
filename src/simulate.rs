use anyhow::Result;
use ethnum::U256;
use parking_lot::RwLockReadGuard;
use tracing::info;

use crate::{types::curve::Curve, utils::pricing::SafeMath};

/// Returns the index where `x` should be inserted to maintain sorted order.
/// If `x` is already present, the insertion point will be before (to the left of) any existing entries.
fn bisect_left<T: Ord>(slice: &[T], x: &T) -> usize {
    let mut low = 0;
    let mut high = slice.len();

    while low < high {
        let mid = (low + high) / 2;
        if &slice[mid] < x {
            low = mid + 1;
        } else {
            high = mid;
        }
    }

    low
}

/// Linearly interpolates between two points (x0, y0) and (x1, y1) for a given x.
///
/// Formula:
/// y = y0 + (x - x0) * (y1 - y0) / (x1 - x0)
///
/// # Panics
/// Panics if x0 == x1 (division by zero).
pub fn lin_interp(x0: &U256, y0: &U256, x1: &U256, y1: &U256, x: &U256) -> Result<U256> {
    assert!(x1 != x0, "x0 and x1 must not be equal");

    let x_diff = x.safe_sub(x0)?;
    let x_range = x1.safe_sub(x0)?;

    // Handle y direction (could be increasing or decreasing)
    let y_result = if y1 >= y0 {
        let y_diff = y1.safe_sub(y0)?;
        let fraction = x_diff.safe_mul(&y_diff)?.safe_div(&x_range)?;
        y0.safe_add(&fraction)?
    } else {
        let y_diff = y0.safe_sub(y1)?;
        let fraction = x_diff.safe_mul(&y_diff)?.safe_div(&x_range)?;
        y0.safe_sub(&fraction)?
    };

    Ok(y_result)
}

pub fn swap(
    curve: RwLockReadGuard<Curve>,
    zero_for_one: bool,
    amount_in: U256,
    clamp_outside: bool,
) -> Result<U256> {
    info!("Swapping amount in: {:?}", amount_in);

    assert!(
        curve.curve_points_zero_to_one.len() > 0,
        "No curve points found"
    );
    assert!(
        curve.curve_points_one_to_zero.len() > 0,
        "No curve points found"
    );

    let mut xs = Vec::new();
    let mut ys = Vec::new();

    let curve_points = if zero_for_one {
        &curve.curve_points_zero_to_one
    } else {
        &curve.curve_points_one_to_zero
    };

    for point in curve_points.iter() {
        xs.push(
            U256::from_str_radix(&point.input_amount, 10)
                .map_err(|_| anyhow::anyhow!("Invalid input amount: {}", point.input_amount))
                .unwrap(),
        );
        ys.push(
            U256::from_str_radix(&point.output_amount, 10)
                .map_err(|_| anyhow::anyhow!("Invalid output amount: {}", point.output_amount))
                .unwrap(),
        );
    }

    let n = xs.len();
    let i = bisect_left(&xs, &amount_in);

    // exact match
    if i < n && xs[i] == amount_in {
        return Ok(ys[i]);
    };

    // if amount_in is left of curve range
    if i == 0 {
        if clamp_outside || n == 1 {
            return Ok(ys[0]);
        }
        return lin_interp(&xs[0], &ys[0], &xs[1], &ys[1], &amount_in);
    }

    // if amount_in is right of curve range
    if i == n {
        if clamp_outside || n == 1 {
            let y = ys[n - 1];
            return Ok(y);
        }
        return lin_interp(&xs[n - 2], &ys[n - 2], &xs[n - 1], &ys[n - 1], &amount_in);
    }

    // interpolation between two points
    return lin_interp(&xs[i - 1], &ys[i - 1], &xs[i], &ys[i], &amount_in);
}
