use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TransactionStatus {
    Realized,
    Planned,
    Scheduled,
    Forecasted,
    Estimated,
    Recurring,
    Conditional,
    #[serde(rename = "to_negotiate")]
    ToNegotiate,
    #[serde(rename = "strategic_open")]
    StrategicOpen,
    #[serde(rename = "ai_draft")]
    AiDraft,
    #[serde(rename = "shadow_only")]
    ShadowOnly,
}

impl TransactionStatus {
    /// Statuses that enter the base cashflow projection.
    /// According to Section 5.2 of product.md.
    pub fn enters_base_cashflow(&self) -> bool {
        matches!(
            self,
            Self::Realized
                | Self::Planned
                | Self::Scheduled
                | Self::Forecasted
                | Self::Estimated
                | Self::Recurring
        )
    }

    /// Returns `true` if the status represents debt, controlled delay
    /// or renegotiated liability — cases that are exempt from the Cash Golden Rule.
    ///
    /// According to Section 5.1 of product.md:
    ///   "except if explicitly classified as debt,
    ///    controlled delay or renegotiated liability."
    pub fn is_exempt_from_cash_rule(&self) -> bool {
        matches!(
            self,
            Self::StrategicOpen // Controlled delay
                | Self::ToNegotiate     // Liability in renegotiation
        )
    }

    // Legacy alias — kept for compatibility with existing code.
    #[deprecated(note = "use enters_base_cashflow()")]
    pub fn enter_base_cashflow(&self) -> bool {
        self.enters_base_cashflow()
    }
}

impl std::fmt::Display for TransactionStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Realized => "realized",
            Self::Planned => "planned",
            Self::Scheduled => "scheduled",
            Self::Forecasted => "forecasted",
            Self::Estimated => "estimated",
            Self::Recurring => "recurring",
            Self::Conditional => "conditional",
            Self::ToNegotiate => "to_negotiate",
            Self::StrategicOpen => "strategic_open",
            Self::AiDraft => "ai_draft",
            Self::ShadowOnly => "shadow_only",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PriorityLevel {
    Critical,
    High,
    Medium,
    Low,
    Strategic,
}

impl PriorityLevel {
    /// Strategic priority receives special treatment:
    /// instead of blocking, it is routed to an alternative scenario.
    /// According to the table in Section 5.1: "Delayable strategic outflow -> Enters alternative scenario"
    pub fn routes_to_scenario(&self) -> bool {
        matches!(self, Self::Strategic)
    }
}

impl std::fmt::Display for PriorityLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Critical => "critical",
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
            Self::Strategic => "strategic",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: Uuid,
    /// Workspace this transaction belongs to (multi-tenant isolation).
    pub workspace_id: Uuid,
    pub title: String,
    pub category: String,
    pub status: TransactionStatus,
    pub priority: PriorityLevel,
    pub valid_date: NaiveDate,
    /// Accounting category that identifies if it's debt/renegotiated liability.
    /// Examples: "personal_debt", "renegotiated_liability", "controlled_delay".
    pub debt_tag: Option<DebtTag>,
}


/// Classifies transactions that represent special obligations
/// exempt from the Cash Golden Rule.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DebtTag {
    /// Personal Debt (e.g. Bradesco, Recovery, Claro, Nubank)
    PersonalDebt,
    /// Renegotiated liability with a new schedule
    RenegotiatedLiability,
    /// Controlled delay — strategic decision to delay payment
    ControlledDelay,
    /// Financing with fixed installments (e.g. Caixa, JVeiga)
    Financing,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditioned_transaction_should_not_enter_base_cashflow() {
        assert!(!TransactionStatus::Conditional.enters_base_cashflow());
    }

    #[test]
    fn status_display_matches_db_enum() {
        assert_eq!(TransactionStatus::Realized.to_string(), "realized");
        assert_eq!(TransactionStatus::ToNegotiate.to_string(), "to_negotiate");
        assert_eq!(TransactionStatus::StrategicOpen.to_string(), "strategic_open");
        assert_eq!(TransactionStatus::AiDraft.to_string(), "ai_draft");
        assert_eq!(TransactionStatus::ShadowOnly.to_string(), "shadow_only");
    }

    #[test]
    fn priority_display_matches_db_enum() {
        assert_eq!(PriorityLevel::Critical.to_string(), "critical");
        assert_eq!(PriorityLevel::Strategic.to_string(), "strategic");
    }
}
