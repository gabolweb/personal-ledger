use thiserror::Error;

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("money amount must be positive")]
    NonPositiveAmount,

    #[error("ledger transaction is unbalanced: debits={debits_cents}, credits={credits_cents}")]
    UnbalancedLedger {
        debits_cents: i64,
        credits_cents: i64,
    },

    #[error("realized transactions cannot be edited directly")]
    PastImmutabilityViolation,

    // ── Regra de Ouro do Caixa ──────────────────────────────────────────────

    #[error(
        "Regra de Ouro: saída de R$ {outflow_display} em {date} deixaria saldo negativo \
         (projetado: R$ {projected_display}). Transação: {title}"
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
        "ALERTA MÁXIMO: saída CRÍTICA '{title}' de R$ {outflow_display} em {date} \
         não tem caixa suficiente (projetado: R$ {projected_display}). \
         Requer ação imediata!"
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
        "Saída estratégica '{title}' de R$ {outflow_display} em {date} \
         deixaria saldo negativo. Direcionada para cenário alternativo."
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
    /// Helper para formatar centavos como "1.234,56" no padrão brasileiro.
    pub fn format_brl_cents(cents: i64) -> String {
        let abs = cents.unsigned_abs();
        let reais = abs / 100;
        let centavos = abs % 100;
        let sign = if cents < 0 { "-" } else { "" };

        // Separador de milhar
        let reais_str = reais.to_string();
        let mut formatted = String::new();
        for (i, ch) in reais_str.chars().rev().enumerate() {
            if i > 0 && i % 3 == 0 {
                formatted.push('.');
            }
            formatted.push(ch);
        }
        let formatted: String = formatted.chars().rev().collect();

        format!("{}{},{:02}", sign, formatted, centavos)
    }
}

