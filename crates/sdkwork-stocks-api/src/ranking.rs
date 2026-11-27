//! Leaderboard metrics for the cross-market ranking endpoint.
//!
//! The store builds its `ORDER BY` from a SQL fragment, so the fragment must never
//! come from request text. This module is that closed set: a request names a
//! metric, the metric maps to a constant, and anything unrecognised is rejected
//! before a query is built.

/// A quantity a leaderboard can rank by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RankingMetric {
    /// Session change in basis points; the "top gainers" / "top losers" board.
    Change,
    /// Latest total market capitalisation.
    MarketCap,
    /// Session traded value.
    Amount,
}

impl RankingMetric {
    /// Parse the wire value. Returns `None` for anything not explicitly supported.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "change" => Some(Self::Change),
            "market_cap" | "marketCap" => Some(Self::MarketCap),
            "amount" => Some(Self::Amount),
            _ => None,
        }
    }

    /// The canonical wire value, echoed back in the response.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Change => "change",
            Self::MarketCap => "market_cap",
            Self::Amount => "amount",
        }
    }

    /// SQL fragment used both for the window rank and for the row order.
    ///
    /// Money is stored as exact minor-unit decimal strings, so it is cast to
    /// `numeric` before ordering; ordering the text directly would sort
    /// lexicographically and put "9" after "10". `NULLS LAST` keeps instruments
    /// the source did not price at the bottom instead of at the top of a
    /// descending board, where a missing value would masquerade as the extreme.
    #[must_use]
    pub fn order_expression(self, descending: bool) -> &'static str {
        match (self, descending) {
            (Self::Change, true) => "s.change_bps DESC NULLS LAST",
            (Self::Change, false) => "s.change_bps ASC NULLS LAST",
            (Self::MarketCap, true) => {
                "CAST(s.total_market_cap_minor AS numeric) DESC NULLS LAST"
            }
            (Self::MarketCap, false) => {
                "CAST(s.total_market_cap_minor AS numeric) ASC NULLS LAST"
            }
            (Self::Amount, true) => "CAST(s.amount_minor AS numeric) DESC NULLS LAST",
            (Self::Amount, false) => "CAST(s.amount_minor AS numeric) ASC NULLS LAST",
        }
    }

    /// The column whose absence disqualifies an instrument from this board.
    #[must_use]
    pub fn presence_expression(self) -> &'static str {
        match self {
            Self::Change => "s.change_bps",
            Self::MarketCap => "s.total_market_cap_minor",
            Self::Amount => "s.amount_minor",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RankingMetric;

    #[test]
    fn wire_values_round_trip() {
        for metric in [
            RankingMetric::Change,
            RankingMetric::MarketCap,
            RankingMetric::Amount,
        ] {
            assert_eq!(RankingMetric::parse(metric.as_str()), Some(metric));
        }
        // The camelCase alias exists because the OpenAPI field is `marketCap`-ish
        // in neighbouring endpoints; both spellings must resolve to one metric.
        assert_eq!(
            RankingMetric::parse("marketCap"),
            Some(RankingMetric::MarketCap)
        );
    }

    #[test]
    fn unknown_metric_is_rejected() {
        assert_eq!(RankingMetric::parse(""), None);
        assert_eq!(RankingMetric::parse("change_bps"), None);
        assert_eq!(RankingMetric::parse("1; DROP TABLE stock_quote_snapshot"), None);
    }

    #[test]
    fn order_expressions_are_constants_and_never_echo_input() {
        let all = [
            RankingMetric::Change,
            RankingMetric::MarketCap,
            RankingMetric::Amount,
        ];
        for metric in all {
            for descending in [true, false] {
                let expression = metric.order_expression(descending);
                // Only ever a column of the snapshot alias, optionally wrapped in a
                // cast — never caller text.
                assert!(expression.contains("s."));
                assert!(expression.contains("NULLS LAST"));
                assert!(expression.ends_with(if descending {
                    "DESC NULLS LAST"
                } else {
                    "ASC NULLS LAST"
                }));
                // Money is ordered numerically, never as text.
                if metric == RankingMetric::Change {
                    assert!(expression.starts_with("s.change_bps"));
                } else {
                    assert!(expression.starts_with("CAST(s."));
                    assert!(expression.contains("AS numeric)"));
                }
            }
        }
    }
}
