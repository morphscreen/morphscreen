//! The plans (decided 2026-10-23, roadmap K5): a free tier held by a daily
//! and a monthly limit, then calls by the month. Yearly is twelve months at
//! 20% off. A call is a chat or AG-UI request that brought an answer back;
//! renders count apart, free within a fair-use limit.

pub struct Plan {
    pub name: &'static str,
    /// Calls a month, and a day (the free tier only).
    pub monthly: u32,
    pub daily: Option<u32>,
    /// Requests a minute and streams at once, per key.
    pub per_minute: u32,
    pub streams: u32,
    /// Renders a month, the fair-use limit.
    pub renders: u32,
    /// Dollars a month, and a year (20% off twelve months).
    pub usd_month: u32,
    pub usd_year: u32,
}

pub const PLANS: &[Plan] = &[
    Plan { name: "free", monthly: 1_000, daily: Some(100), per_minute: 10, streams: 2, renders: 10_000, usd_month: 0, usd_year: 0 },
    Plan { name: "build", monthly: 25_000, daily: None, per_minute: 60, streams: 10, renders: 250_000, usd_month: 49, usd_year: 470 },
    Plan { name: "scale", monthly: 300_000, daily: None, per_minute: 300, streams: 50, renders: 3_000_000, usd_month: 499, usd_year: 4_790 },
];

pub fn plan(name: &str) -> Option<&'static Plan> {
    PLANS.iter().find(|p| p.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_year_is_twelve_months_at_twenty_percent_off_rounded_down() {
        for p in PLANS {
            assert_eq!(p.usd_year, p.usd_month * 12 * 8 / 10, "{}", p.name);
        }
        assert!(plan("free").unwrap().daily.is_some() && plan("build").unwrap().daily.is_none());
    }
}
