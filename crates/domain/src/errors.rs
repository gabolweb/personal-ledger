use thiserror::Error;

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("money amount must not be negative")]
    NegativeAmount,

    #[error("ledger transaction is unbalanced: debits={debits_cents}, credits={credits_cents}")]
    UnbalancedLedger {
        debits_cents: i64,
        credits_cents: i64,
    },

    #[error("realized transactions cannot be edited directly")]
    PastImmutabilityViolation,

    // ── Cash Golden Rule ──────────────────────────────────────────────

    #[error(
        "Golden Rule: outflow of $ {outflow_display} on {date} would leave negative balance \
         (projected: $ {projected_display}). Transaction: {title}"
    )]
    NegativeBalanceBlocked {
        title: String,
        date: String,
        outflow_cents: i64,
        projected_balance_cents: i64,
        /// Formatado como "1.234,56" para exibição
        outflow_display: String,
        projected_display: String,
    },

    #[error(
        "MAXIMUM ALERT: CRITICAL outflow '{title}' of $ {outflow_display} on {date} \
         does not have enough cash (projected: $ {projected_display}). \
         Immediate action required!"
    )]
    NegativeBalanceCritical {
        title: String,
        date: String,
        outflow_cents: i64,
        projected_balance_cents: i64,
        outflow_display: String,
        projected_display: String,
    },

    #[error(
        "Strategic outflow '{title}' of $ {outflow_display} on {date} \
         would leave negative balance. Routed to alternative scenario."
    )]
    StrategicRouteToScenario {
        title: String,
        date: String,
        outflow_cents: i64,
        projected_balance_cents: i64,
        outflow_display: String,
        projected_display: String,
    },
}

impl DomainError {
    /// Helper to format cents as "1,234.56" in US standard.
    pub fn format_currency_cents(cents: i64) -> String {
        let abs = cents.unsigned_abs();
        let dollars = abs / 100;
        let cents_rem = abs % 100;
        let sign = if cents < 0 { "-" } else { "" };

        // Thousands separator
        let dollars_str = dollars.to_string();
        let mut formatted = String::new();
        for (i, ch) in dollars_str.chars().rev().enumerate() {
            if i > 0 && i % 3 == 0 {
                formatted.push(',');
            }
            formatted.push(ch);
        }
        let formatted: String = formatted.chars().rev().collect();

        format!("{}{}.{:02}", sign, formatted, cents_rem)
    }
}

