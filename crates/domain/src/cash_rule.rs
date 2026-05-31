//! # Golden Rule do Caixa
//!
//! Implementação da regra central de controle financeiro (Seção 5.1 do product.md):
//!
//! > Nenhuma saída confirmada pode deixar o saldo acumulado negativo,
//! > exceto se classificada como dívida, atraso controlado ou passivo renegociado.
//!
//! ## Tabela de decisão
//!
//! | Caso                           | Ação                           |
//! |--------------------------------|--------------------------------|
//! | Saída com saldo suficiente     | `Allowed`                      |
//! | Saída prevista sem saldo       | `BlockedNegativeBalance`       |
//! | Saída condicionada             | `SkippedNotInBaseFlow`         |
//! | Saída estratégica atrasável    | `RouteToScenario`              |
//! | Saída crítica sem caixa        | `CriticallAlert`                |
//! | Saída com saldo baixo          | `WarningLowBalance`            |
//! | Isenção (dívida/atraso/passivo)| `ExemptDebtOrControlled`       |

use crate::{CashStatus, DebtTag, DomainError, PriorityLevel, TransactionStatus};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

// ── Validation Result ──────────────────────────────────────────────────

/// Rich validation result of the Golden Rule.
/// Each variant maps to a case in the product decision table.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum CashValidationResult {
    /// Sufficient balance — transaction can proceed.
    Allowed {
        projected_balance_cents: i64,
    },

    /// Balance will be low after transaction (< $ 500.00).
    /// Does not block, but the system must alert.
    WarningLowBalance {
        projected_balance_cents: i64,
        cash_status: CashStatus,
    },

    /// Planned/scheduled outflow without balance — BLOCKS.
    /// The transaction cannot be confirmed without reclassification.
    BlockedNegativeBalance {
        projected_balance_cents: i64,
        deficit_cents: i64,
    },

    /// CRITICAL outflow (JVeiga, Caixa, NF, taxes) without cash — MAXIMUM ALERT.
    /// Does not block automatically (it is an obligation that cannot be sacrificed),
    /// but generates alert at the highest level for immediate action.
    CriticallAlert {
        projected_balance_cents: i64,
        deficit_cents: i64,
    },

    /// Strategic outflow (Prodigen, gadget, reserve) without cash.
    /// Instead of blocking, routes to alternative scenario.
    RouteToScenario {
        projected_balance_cents: i64,
        deficit_cents: i64,
    },

    /// Transaction exempt from rule — is debt, controlled delay or renegotiated liability.
    /// Passes regardless of balance.
    ExemptDebtOrControlled {
        projected_balance_cents: i64,
        exemption_reason: ExemptionReason,
    },

    /// Transaction does not enter base flow (conditional, ai_draft, shadow_only).
    /// Does not need cash validation.
    SkippedNotInBaseFlow,
}

/// Reason for exemption from the Golden Rule.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExemptionReason {
    /// Status is strategic_open (controlled delay)
    ControlledDelay,
    /// Status is to_negotiate (liability in renegotiation)
    LiabilityInNegotiation,
    /// Transaction marked with explicit DebtTag
    DebtTag(String),
}

impl CashValidationResult {
    /// Returns `true` if transaction can proceed (even with warning).
    pub fn is_allowed(&self) -> bool {
        matches!(
            self,
            Self::Allowed { .. }
                | Self::WarningLowBalance { .. }
                | Self::CriticallAlert { .. }
                | Self::ExemptDebtOrControlled { .. }
                | Self::SkippedNotInBaseFlow
        )
    }

    /// Returns `true` if transaction was blocked.
    pub fn is_blocked(&self) -> bool {
        matches!(
            self,
            Self::BlockedNegativeBalance { .. } | Self::RouteToScenario { .. }
        )
    }

    /// Returns `true` if it should generate an alert for the user.
    pub fn requires_alert(&self) -> bool {
        matches!(
            self,
            Self::WarningLowBalance { .. }
                | Self::CriticallAlert { .. }
                | Self::RouteToScenario { .. }
                | Self::BlockedNegativeBalance { .. }
        )
    }
}

// ── Input for Validation ────────────────────────────────────────────────────

/// Data needed to validate an outflow against the Golden Rule.
/// The application layer builds this struct from command + projection.
pub struct CashRuleInput {
    pub title: String,
    pub valid_date: NaiveDate,
    pub status: TransactionStatus,
    pub priority: PriorityLevel,
    pub debt_tag: Option<DebtTag>,
    /// Total outflow amount of transaction (in cents, positive).
    pub outflow_cents: i64,
    /// Projected balance BEFORE this transaction on the specified date.
    pub projected_balance_before_cents: i64,
}

// ── Constants ──────────────────────────────────────────────────────────────

/// Low balance threshold: $ 500.00 (50_000 cents).
/// Below this value, we emit WarningLowBalance.
const LOW_BALANCE_THRESHOLD_CENTS: i64 = 50_000;

// ── Validator ───────────────────────────────────────────────────────────────

/// Pure validator for the Cash Golden Rule.
///
/// This is a stateless value object — all logic is pure function
/// that receives data and returns deterministic result.
pub struct CashGoldenRuleValidator;

impl CashGoldenRuleValidator {
    /// Validates an outflow transaction against the Golden Rule.
    ///
    /// ## Decision Flow
    ///
    /// ```text
    /// 1. Status enters base flow?
    ///    NO -> SkippedNotInBaseFlow
    ///    YES -> continue
    ///
    /// 2. Status is exempt (debt/delay)?
    ///    YES -> ExemptDebtOrControlled
    ///    NO -> continue
    ///
    /// 3. Transaction has explicit DebtTag?
    ///    YES -> ExemptDebtOrControlled
    ///    NO -> continue
    ///
    /// 4. Outflow is positive? (sanity check)
    ///    NO (outflow == 0) -> Allowed
    ///    YES -> continue
    ///
    /// 5. Projected balance after transaction >= 0?
    ///    YES and >= threshold -> Allowed
    ///    YES and < threshold  -> WarningLowBalance
    ///    NO -> go to step 6
    ///
    /// 6. Negative balance:
    ///    Strategic Priority -> RouteToScenario
    ///    Prioridade Crítica     → CriticallAlert
    ///    Others                 -> BlockedNegativeBalance
    /// ```
    pub fn validate(input: &CashRuleInput) -> CashValidationResult {
        // ── Step 1: Status that does not enter base flow ──────────────────
        if !input.status.enters_base_cashflow() {
            // Exception: exempt statuses that enter the flow (strategic_open)
            // Are captured by enters_base_cashflow as false,
            // but we want to mark them as exempt, not as "skipped".
            if input.status.is_exempt_from_cash_rule() {
                let projected = input.projected_balance_before_cents - input.outflow_cents;
                let reason = match input.status {
                    TransactionStatus::StrategicOpen => ExemptionReason::ControlledDelay,
                    TransactionStatus::ToNegotiate => ExemptionReason::LiabilityInNegotiation,
                    _ => unreachable!(),
                };
                return CashValidationResult::ExemptDebtOrControlled {
                    projected_balance_cents: projected,
                    exemption_reason: reason,
                };
            }
            return CashValidationResult::SkippedNotInBaseFlow;
        }

        // ── Step 2: Exempt status within base flow ──────────────────
        // (defensive — currently no status is simultaneously
        //  enters_base_cashflow=true and is_exempt=true, but protects against
        //  future changes)

        // ── Step 3: Explicit DebtTag ───────────────────────────────────
        if let Some(ref tag) = input.debt_tag {
            let projected = input.projected_balance_before_cents - input.outflow_cents;
            let tag_name = match tag {
                DebtTag::PersonalDebt => "personal_debt",
                DebtTag::RenegotiatedLiability => "renegotiated_liability",
                DebtTag::ControlledDelay => "controlled_delay",
                DebtTag::Financing => "financing",
            };
            return CashValidationResult::ExemptDebtOrControlled {
                projected_balance_cents: projected,
                exemption_reason: ExemptionReason::DebtTag(tag_name.to_string()),
            };
        }

        // ── Step 4: Sanity — outflow zero ───────────────────────────────
        if input.outflow_cents <= 0 {
            return CashValidationResult::Allowed {
                projected_balance_cents: input.projected_balance_before_cents,
            };
        }

        // ── Step 5: Calculate projected balance after transaction ─────────────
        let projected_after = input.projected_balance_before_cents - input.outflow_cents;

        if projected_after >= 0 {
            // Positive balance — verify if it is below the alert threshold
            let cash_status = CashStatus::from_accumulated(projected_after);
            if projected_after < LOW_BALANCE_THRESHOLD_CENTS {
                return CashValidationResult::WarningLowBalance {
                    projected_balance_cents: projected_after,
                    cash_status,
                };
            }
            return CashValidationResult::Allowed {
                projected_balance_cents: projected_after,
            };
        }

        // ── Step 6: Negative balance — decide by priority ─────────────
        let deficit_cents = projected_after.unsigned_abs() as i64;

        // Strategic -> alternative scenario (does not block, routes)
        if input.priority.routes_to_scenario() {
            return CashValidationResult::RouteToScenario {
                projected_balance_cents: projected_after,
                deficit_cents,
            };
        }

        // Critical -> maximum alert (cannot be sacrificed without explicit action)
        if input.priority == PriorityLevel::Critical {
            return CashValidationResult::CriticallAlert {
                projected_balance_cents: projected_after,
                deficit_cents,
            };
        }

        // Other priorities -> block
        CashValidationResult::BlockedNegativeBalance {
            projected_balance_cents: projected_after,
            deficit_cents,
        }
    }

    /// Converts a blocking result into a DomainError for propagation.
    /// Used by application service when it needs to return an error.
    pub fn to_domain_error(input: &CashRuleInput, result: &CashValidationResult) -> Option<DomainError> {
        let projected_after = input.projected_balance_before_cents - input.outflow_cents;
        let outflow_display = DomainError::format_currency_cents(input.outflow_cents);
        let projected_display = DomainError::format_currency_cents(projected_after);
        let date_str = input.valid_date.to_string();

        match result {
            CashValidationResult::BlockedNegativeBalance { .. } => {
                Some(DomainError::NegativeBalanceBlocked {
                    title: input.title.clone(),
                    date: date_str,
                    outflow_cents: input.outflow_cents,
                    projected_balance_cents: projected_after,
                    outflow_display,
                    projected_display,
                })
            }
            CashValidationResult::CriticallAlert { .. } => {
                Some(DomainError::NegativeBalanceCritical {
                    title: input.title.clone(),
                    date: date_str,
                    outflow_cents: input.outflow_cents,
                    projected_balance_cents: projected_after,
                    outflow_display,
                    projected_display,
                })
            }
            CashValidationResult::RouteToScenario { .. } => {
                Some(DomainError::StrategicRouteToScenario {
                    title: input.title.clone(),
                    date: date_str,
                    outflow_cents: input.outflow_cents,
                    projected_balance_cents: projected_after,
                    outflow_display,
                    projected_display,
                })
            }
            _ => None,
        }
    }
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── Helpers ──────────────────────────────────────────────────────────────

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn base_input() -> CashRuleInput {
        CashRuleInput {
            title: "Test".to_string(),
            valid_date: date("2026-06-15"),
            status: TransactionStatus::Planned,
            priority: PriorityLevel::Medium,
            debt_tag: None,
            outflow_cents: 10_000,                 // R$ 100,00
            projected_balance_before_cents: 100_000, // R$ 1.000,00
        }
    }

    // ── Case 1: Outflow with sufficient balance -> Allowed ────────────────────────

    #[test]
    fn outflow_with_comfortable_balance_is_allowed() {
        let input = base_input();
        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        assert!(!result.is_blocked());
        match result {
            CashValidationResult::Allowed { projected_balance_cents } => {
                assert_eq!(projected_balance_cents, 90_000); // 100k - 10k
            }
            _ => panic!("Expected Allowed, received {:?}", result),
        }
    }

    // ── Case 2: Outflow with low balance -> WarningLowBalance ──────────────────

    #[test]
    fn outflow_that_leaves_low_balance_generates_warning() {
        let mut input = base_input();
        input.projected_balance_before_cents = 55_000; // R$ 550,00
        input.outflow_cents = 10_000;                   // R$ 100,00
        // Result: $ 450 -> below $ 500 threshold

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed()); // Warning DOES NOT block
        assert!(result.requires_alert());
        assert!(matches!(result, CashValidationResult::WarningLowBalance { .. }));
    }

    #[test]
    fn balance_exactly_at_threshold_is_allowed() {
        let mut input = base_input();
        input.projected_balance_before_cents = 60_000; // R$ 600
        input.outflow_cents = 10_000;                   // R$ 100
        // Result: $ 500 = exactly at threshold

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(matches!(result, CashValidationResult::Allowed { .. }));
    }

    // ── Case 3: Planned outflow without balance -> BlockedNegativeBalance ───────────

    #[test]
    fn planned_outflow_without_balance_is_blocked() {
        let mut input = base_input();
        input.projected_balance_before_cents = 5_000;  // R$ 50
        input.outflow_cents = 10_000;                   // R$ 100
        // Result: -$ 50

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_blocked());
        assert!(result.requires_alert());
        match result {
            CashValidationResult::BlockedNegativeBalance {
                projected_balance_cents,
                deficit_cents,
            } => {
                assert_eq!(projected_balance_cents, -5_000);
                assert_eq!(deficit_cents, 5_000);
            }
            _ => panic!("Expected BlockedNegativeBalance, received {:?}", result),
        }
    }

    // ── Case 4: Conditional outflow -> SkippedNotInBaseFlow ──────────────────

    #[test]
    fn conditional_outflow_does_not_enter_flow() {
        let mut input = base_input();
        input.status = TransactionStatus::Conditional;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        assert!(matches!(result, CashValidationResult::SkippedNotInBaseFlow));
    }

    #[test]
    fn ai_draft_does_not_enter_flow() {
        let mut input = base_input();
        input.status = TransactionStatus::AiDraft;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(matches!(result, CashValidationResult::SkippedNotInBaseFlow));
    }

    #[test]
    fn shadow_only_does_not_enter_flow() {
        let mut input = base_input();
        input.status = TransactionStatus::ShadowOnly;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(matches!(result, CashValidationResult::SkippedNotInBaseFlow));
    }

    // ── Case 5: Strategic outflow -> RouteToScenario ────────────────────────

    #[test]
    fn strategic_outflow_without_balance_goes_to_scenario() {
        let mut input = base_input();
        input.priority = PriorityLevel::Strategic;
        input.projected_balance_before_cents = 5_000;
        input.outflow_cents = 10_000;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_blocked());
        assert!(matches!(result, CashValidationResult::RouteToScenario { .. }));
    }

    #[test]
    fn strategic_outflow_with_sufficient_balance_is_allowed() {
        let mut input = base_input();
        input.priority = PriorityLevel::Strategic;
        // With sufficient balance, does not route to scenario

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
    }

    // ── Caso 6: Saída crítica sem caixa → CriticallAlert ─────────────────────

    #[test]
    fn critical_outflow_without_cash_generates_maximum_alert() {
        let mut input = base_input();
        input.title = "JVeiga entrada 1/2".to_string();
        input.priority = PriorityLevel::Critical;
        input.projected_balance_before_cents = 100_000; // R$ 1.000
        input.outflow_cents = 470_000;                   // R$ 4.700

        let result = CashGoldenRuleValidator::validate(&input);

        // CriticallAlert NÃO bloqueia (é obrigação que não pode ser sacrificada)
        // but requires immediate action
        assert!(result.is_allowed());
        assert!(result.requires_alert());
        match result {
            CashValidationResult::CriticallAlert {
                projected_balance_cents,
                deficit_cents,
            } => {
                assert_eq!(projected_balance_cents, -370_000);
                assert_eq!(deficit_cents, 370_000);
            }
            _ => panic!("Esperava CriticallAlert, recebeu {:?}", result),
        }
    }

    #[test]
    fn critical_outflow_with_balance_is_allowed_normally() {
        let mut input = base_input();
        input.priority = PriorityLevel::Critical;
        // With sufficient balance, does not generate alert

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(matches!(result, CashValidationResult::Allowed { .. }));
    }

    // ── Exemptions: debt / delay / liability ─────────────────────────────────

    #[test]
    fn strategic_open_is_exempt() {
        let mut input = base_input();
        input.status = TransactionStatus::StrategicOpen;
        input.projected_balance_before_cents = 0; // Without balance

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        assert!(matches!(
            result,
            CashValidationResult::ExemptDebtOrControlled { .. }
        ));
    }

    #[test]
    fn to_negotiate_is_exempt() {
        let mut input = base_input();
        input.status = TransactionStatus::ToNegotiate;
        input.projected_balance_before_cents = 0;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        match result {
            CashValidationResult::ExemptDebtOrControlled {
                exemption_reason, ..
            } => {
                assert!(matches!(exemption_reason, ExemptionReason::LiabilityInNegotiation));
            }
            _ => panic!("Expected ExemptDebtOrControlled"),
        }
    }

    #[test]
    fn debt_tag_personal_debt_is_exempt_even_without_balance() {
        let mut input = base_input();
        input.debt_tag = Some(DebtTag::PersonalDebt);
        input.projected_balance_before_cents = 0;
        input.outflow_cents = 50_000; // R$ 500

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        match result {
            CashValidationResult::ExemptDebtOrControlled {
                exemption_reason,
                projected_balance_cents,
            } => {
                assert_eq!(projected_balance_cents, -50_000);
                match exemption_reason {
                    ExemptionReason::DebtTag(tag) => assert_eq!(tag, "personal_debt"),
                    _ => panic!("Expected DebtTag"),
                }
            }
            _ => panic!("Expected ExemptDebtOrControlled"),
        }
    }

    #[test]
    fn debt_tag_financing_is_exempt() {
        let mut input = base_input();
        input.debt_tag = Some(DebtTag::Financing);
        input.projected_balance_before_cents = 50_000; // R$ 500
        input.outflow_cents = 470_000;                  // R$ 4.700

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        assert!(matches!(
            result,
            CashValidationResult::ExemptDebtOrControlled { .. }
        ));
    }

    // ── Edge cases ──────────────────────────────────────────────────────────

    #[test]
    fn zero_outflow_is_allowed() {
        let mut input = base_input();
        input.outflow_cents = 0;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(matches!(result, CashValidationResult::Allowed { .. }));
    }

    #[test]
    fn balance_exactly_zero_after_transaction_generates_warning() {
        let mut input = base_input();
        input.projected_balance_before_cents = 10_000; // R$ 100
        input.outflow_cents = 10_000;                   // R$ 100
        // Result: $ 0 — not negative, but below threshold

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        assert!(matches!(result, CashValidationResult::WarningLowBalance { .. }));
    }

    #[test]
    fn high_priority_without_balance_is_blocked() {
        let mut input = base_input();
        input.priority = PriorityLevel::High;
        input.projected_balance_before_cents = 5_000;
        input.outflow_cents = 10_000;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_blocked());
        assert!(matches!(
            result,
            CashValidationResult::BlockedNegativeBalance { .. }
        ));
    }

    #[test]
    fn low_priority_without_balance_is_blocked() {
        let mut input = base_input();
        input.priority = PriorityLevel::Low;
        input.projected_balance_before_cents = 5_000;
        input.outflow_cents = 10_000;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_blocked());
    }

    // ── to_domain_error ─────────────────────────────────────────────────────

    #[test]
    fn blocked_generates_domain_error() {
        let mut input = base_input();
        input.projected_balance_before_cents = 5_000;
        input.outflow_cents = 10_000;

        let result = CashGoldenRuleValidator::validate(&input);
        let error = CashGoldenRuleValidator::to_domain_error(&input, &result);

        assert!(error.is_some());
        let err = error.unwrap();
        let msg = err.to_string();
        assert!(msg.contains("Golden Rule"));
        assert!(msg.contains("Test")); // title
    }

    #[test]
    fn critical_generates_domain_error_with_maximum_alert() {
        let mut input = base_input();
        input.priority = PriorityLevel::Critical;
        input.projected_balance_before_cents = 5_000;
        input.outflow_cents = 10_000;

        let result = CashGoldenRuleValidator::validate(&input);
        let error = CashGoldenRuleValidator::to_domain_error(&input, &result);

        assert!(error.is_some());
        let msg = error.unwrap().to_string();
        assert!(msg.contains("MAXIMUM ALERT"));
    }

    #[test]
    fn allowed_does_not_generate_domain_error() {
        let input = base_input();
        let result = CashGoldenRuleValidator::validate(&input);
        let error = CashGoldenRuleValidator::to_domain_error(&input, &result);

        assert!(error.is_none());
    }

    // ── Currency Formatting ───────────────────────────────────────────────────

    #[test]
    fn currency_cents_format() {
        assert_eq!(DomainError::format_currency_cents(0), "0.00");
        assert_eq!(DomainError::format_currency_cents(1), "0.01");
        assert_eq!(DomainError::format_currency_cents(100), "1.00");
        assert_eq!(DomainError::format_currency_cents(24_990), "249.90");
        assert_eq!(DomainError::format_currency_cents(140_000), "1,400.00");
        assert_eq!(DomainError::format_currency_cents(470_000), "4,700.00");
        assert_eq!(DomainError::format_currency_cents(1_400_000), "14,000.00");
        assert_eq!(DomainError::format_currency_cents(-370_000), "-3,700.00");
    }

    // ── All statuses that enter the base flow are validated ──────────────

    #[test]
    fn all_base_flow_statuses_are_validated() {
        let base_statuses = vec![
            TransactionStatus::Realized,
            TransactionStatus::Planned,
            TransactionStatus::Scheduled,
            TransactionStatus::Forecasted,
            TransactionStatus::Estimated,
            TransactionStatus::Recurring,
        ];

        for status in base_statuses {
            let input = CashRuleInput {
                title: format!("Test {:?}", status),
                valid_date: date("2026-06-15"),
                status,
                priority: PriorityLevel::Medium,
                debt_tag: None,
                outflow_cents: 200_000,              // R$ 2.000
                projected_balance_before_cents: 100_000, // R$ 1.000
            };

            let result = CashGoldenRuleValidator::validate(&input);

            // All should be blocked (insufficient balance, medium priority)
            assert!(
                result.is_blocked(),
                "Status {:?} should be blocked with insufficient balance",
                input.title
            );
        }
    }
}
