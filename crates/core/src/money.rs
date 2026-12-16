use serde::{Deserialize, Deserializer};

const MICRO_PER_USD: u128 = 1_000_000;

pub fn micro_usd_from_usd(usd: f64) -> Result<u64, String> {
    if !usd.is_finite() || usd < 0.0 {
        return Err(format!(
            "money `{usd}` is not a finite amount of at least 0 USD"
        ));
    }
    if usd == 0.0 {
        return Ok(0);
    }
    let text = format!("{usd}");
    let (whole, fraction) = text.split_once('.').unwrap_or((text.as_str(), ""));
    let too_large = || format!("money `{usd}` USD does not fit in 64-bit micro-USD");
    let whole: u128 = whole.parse().map_err(|_| too_large())?;
    let mut digits = fraction.bytes().map(|b| u128::from(b - b'0'));
    let mut micro = whole.checked_mul(MICRO_PER_USD).ok_or_else(too_large)?;
    let mut place = MICRO_PER_USD / 10;
    while place > 0 {
        micro += digits.next().unwrap_or(0) * place;
        place /= 10;
    }
    let first_dropped = digits.next().unwrap_or(0);
    let rest_dropped = digits.any(|d| d != 0);
    let round_up = match first_dropped {
        0..=4 => false,
        5 => rest_dropped || micro % 2 == 1,
        _ => true,
    };
    if round_up {
        micro += 1;
    }
    u64::try_from(micro).map_err(|_| too_large())
}

pub fn priced_first(cost_micro_usd: Option<u64>) -> (bool, u64) {
    (cost_micro_usd.is_none(), cost_micro_usd.unwrap_or(0))
}

pub(crate) fn declared<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

pub(crate) fn read_cost(
    micro: Option<Option<u64>>,
    usd: Option<f64>,
    owner: &str,
) -> Result<Option<u64>, String> {
    match (micro, usd) {
        (Some(_), Some(_)) => Err(format!(
            "{owner} carries both `cost_micro_usd` and `cost_usd`; keep `cost_micro_usd`"
        )),
        (Some(micro), None) => Ok(micro),
        (None, Some(usd)) => micro_usd_from_usd(usd).map(Some),
        (None, None) => Err(format!(
            "{owner} states no cost; write `cost_micro_usd` as an integer, or null when unpriced"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn micro_usd_rounds_half_to_even() {
        for (usd, micro) in [
            (0.25, 250_000),
            (0.0000015, 2),
            (0.0000025, 2),
            (0.0000035, 4),
            (0.00000250001, 3),
            (0.0000004, 0),
            (0.0, 0),
            (-0.0, 0),
            (1e-7, 0),
            (5e-7, 0),
            (1.5e-6, 2),
            (1234.5, 1_234_500_000),
        ] {
            assert_eq!(micro_usd_from_usd(usd), Ok(micro), "{usd}");
        }
    }

    #[test]
    fn micro_usd_refuses_what_is_not_money() {
        for usd in [-0.000001, f64::NAN, f64::INFINITY, 1e300, 1.9e13] {
            assert!(micro_usd_from_usd(usd).is_err(), "{usd}");
        }
        assert!(micro_usd_from_usd(1.8e13).is_ok());
    }

    #[test]
    fn priced_orders_before_unpriced() {
        assert!(priced_first(Some(u64::MAX)) < priced_first(None));
        assert!(priced_first(Some(0)) < priced_first(Some(1)));
    }
}
