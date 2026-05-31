//! # Regra de Ouro do Caixa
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
//! | Saída crítica sem caixa        | `CriticalAlert`                |
//! | Saída com saldo baixo          | `WarningLowBalance`            |
//! | Isenção (dívida/atraso/passivo)| `ExemptDebtOrControlled`       |

use crate::{CashStatus, DebtTag, DomainError, PriorityLevel, TransactionStatus};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

// ── Resultado da validação ──────────────────────────────────────────────────

/// Resultado rico da validação da Regra de Ouro.
/// Cada variante mapeia para um caso da tabela de decisão do produto.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum CashValidationResult {
    /// Saldo suficiente — transação pode prosseguir.
    Allowed {
        projected_balance_cents: i64,
    },

    /// Saldo ficará baixo após a transação (< R$ 500,00).
    /// Não bloqueia, mas o sistema deve alertar.
    WarningLowBalance {
        projected_balance_cents: i64,
        cash_status: CashStatus,
    },

    /// Saída prevista/programada sem saldo — BLOQUEIA.
    /// A transação não pode ser confirmada sem reclassificação.
    BlockedNegativeBalance {
        projected_balance_cents: i64,
        deficit_cents: i64,
    },

    /// Saída CRÍTICA (JVeiga, Caixa, NF, impostos) sem caixa — ALERTA MÁXIMO.
    /// Não bloqueia automaticamente (é uma obrigação que não pode ser sacrificada),
    /// mas gera alerta ao nível mais alto para ação imediata.
    CriticalAlert {
        projected_balance_cents: i64,
        deficit_cents: i64,
    },

    /// Saída estratégica (Prodigen, gadget, reserva) sem caixa.
    /// Em vez de bloquear, redireciona para cenário alternativo.
    RouteToScenario {
        projected_balance_cents: i64,
        deficit_cents: i64,
    },

    /// Transação isenta da regra — é dívida, atraso controlado ou passivo renegociado.
    /// Passa independentemente do saldo.
    ExemptDebtOrControlled {
        projected_balance_cents: i64,
        exemption_reason: ExemptionReason,
    },

    /// Transação não entra no fluxo base (condicionado, rascunho_ia, shadow_only).
    /// Não precisa de validação de caixa.
    SkippedNotInBaseFlow,
}

/// Motivo da isenção da Regra de Ouro.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExemptionReason {
    /// Status é em_aberto_estrategico (atraso controlado)
    AtrasoControlado,
    /// Status é a_negociar (passivo em renegociação)
    PassivoEmNegociacao,
    /// Transação marcada com DebtTag explícita
    DebtTag(String),
}

impl CashValidationResult {
    /// Retorna `true` se a transação pode prosseguir (mesmo com warning).
    pub fn is_allowed(&self) -> bool {
        matches!(
            self,
            Self::Allowed { .. }
                | Self::WarningLowBalance { .. }
                | Self::CriticalAlert { .. }
                | Self::ExemptDebtOrControlled { .. }
                | Self::SkippedNotInBaseFlow
        )
    }

    /// Retorna `true` se a transação foi bloqueada.
    pub fn is_blocked(&self) -> bool {
        matches!(
            self,
            Self::BlockedNegativeBalance { .. } | Self::RouteToScenario { .. }
        )
    }

    /// Retorna `true` se deve gerar alerta para o usuário.
    pub fn requires_alert(&self) -> bool {
        matches!(
            self,
            Self::WarningLowBalance { .. }
                | Self::CriticalAlert { .. }
                | Self::RouteToScenario { .. }
                | Self::BlockedNegativeBalance { .. }
        )
    }
}

// ── Input para validação ────────────────────────────────────────────────────

/// Dados necessários para validar uma saída contra a Regra de Ouro.
/// A camada de aplicação monta esse struct a partir do command + projeção.
pub struct CashRuleInput {
    pub title: String,
    pub valid_date: NaiveDate,
    pub status: TransactionStatus,
    pub priority: PriorityLevel,
    pub debt_tag: Option<DebtTag>,
    /// Valor total de saída da transação (em centavos, positivo).
    pub outflow_cents: i64,
    /// Saldo projetado ANTES desta transação na data especificada.
    pub projected_balance_before_cents: i64,
}

// ── Constantes ──────────────────────────────────────────────────────────────

/// Limiar de saldo baixo: R$ 500,00 (50_000 centavos).
/// Abaixo desse valor, emitimos WarningLowBalance.
const LOW_BALANCE_THRESHOLD_CENTS: i64 = 50_000;

// ── Validador ───────────────────────────────────────────────────────────────

/// Validador puro da Regra de Ouro do Caixa.
///
/// Este é um value object sem estado — toda a lógica é função pura
/// que recebe dados e retorna resultado determinístico.
pub struct CashGoldenRuleValidator;

impl CashGoldenRuleValidator {
    /// Valida uma transação de saída contra a Regra de Ouro.
    ///
    /// ## Fluxo de decisão
    ///
    /// ```text
    /// 1. Status entra no fluxo base?
    ///    NÃO → SkippedNotInBaseFlow
    ///    SIM → continua
    ///
    /// 2. Status é isento (dívida/atraso)?
    ///    SIM → ExemptDebtOrControlled
    ///    NÃO → continua
    ///
    /// 3. Transação tem DebtTag explícita?
    ///    SIM → ExemptDebtOrControlled
    ///    NÃO → continua
    ///
    /// 4. Saída é positiva? (sanity check)
    ///    NÃO (outflow == 0) → Allowed
    ///    SIM → continua
    ///
    /// 5. Saldo projetado após transação >= 0?
    ///    SIM e >= threshold → Allowed
    ///    SIM e < threshold  → WarningLowBalance
    ///    NÃO → vai para step 6
    ///
    /// 6. Saldo negativo:
    ///    Prioridade Estratégica → RouteToScenario
    ///    Prioridade Crítica     → CriticalAlert
    ///    Demais                 → BlockedNegativeBalance
    /// ```
    pub fn validate(input: &CashRuleInput) -> CashValidationResult {
        // ── Step 1: Status que não entra no fluxo base ──────────────────
        if !input.status.enters_base_cashflow() {
            // Exceção: status isentos que entram no fluxo (em_aberto_estrategico)
            // São capturados pelo enters_base_cashflow como false,
            // mas queremos marcar como isentos, não como "skipped".
            if input.status.is_exempt_from_cash_rule() {
                let projected = input.projected_balance_before_cents - input.outflow_cents;
                let reason = match input.status {
                    TransactionStatus::EmAbertoEstrategico => ExemptionReason::AtrasoControlado,
                    TransactionStatus::ANegociar => ExemptionReason::PassivoEmNegociacao,
                    _ => unreachable!(),
                };
                return CashValidationResult::ExemptDebtOrControlled {
                    projected_balance_cents: projected,
                    exemption_reason: reason,
                };
            }
            return CashValidationResult::SkippedNotInBaseFlow;
        }

        // ── Step 2: Status isento dentro do fluxo base ──────────────────
        // (defensivo — atualmente nenhum status é simultaneamente
        //  enters_base_cashflow=true e is_exempt=true, mas protege contra
        //  mudanças futuras)

        // ── Step 3: DebtTag explícita ───────────────────────────────────
        if let Some(ref tag) = input.debt_tag {
            let projected = input.projected_balance_before_cents - input.outflow_cents;
            let tag_name = match tag {
                DebtTag::DividaPf => "divida_pf",
                DebtTag::PassivoRenegociado => "passivo_renegociado",
                DebtTag::AtrasoControlado => "atraso_controlado",
                DebtTag::Financiamento => "financiamento",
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

        // ── Step 5: Calcular saldo projetado após transação ─────────────
        let projected_after = input.projected_balance_before_cents - input.outflow_cents;

        if projected_after >= 0 {
            // Saldo positivo — verificar se está abaixo do limiar de alerta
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

        // ── Step 6: Saldo negativo — decidir por prioridade ─────────────
        let deficit_cents = projected_after.unsigned_abs() as i64;

        // Estratégica → cenário alternativo (não bloqueia, redireciona)
        if input.priority.routes_to_scenario() {
            return CashValidationResult::RouteToScenario {
                projected_balance_cents: projected_after,
                deficit_cents,
            };
        }

        // Crítica → alerta máximo (não pode ser sacrificada sem ação explícita)
        if input.priority == PriorityLevel::Critica {
            return CashValidationResult::CriticalAlert {
                projected_balance_cents: projected_after,
                deficit_cents,
            };
        }

        // Demais prioridades → bloqueia
        CashValidationResult::BlockedNegativeBalance {
            projected_balance_cents: projected_after,
            deficit_cents,
        }
    }

    /// Converte um resultado de bloqueio em DomainError para propagação.
    /// Usado pelo application service quando precisa retornar erro.
    pub fn to_domain_error(input: &CashRuleInput, result: &CashValidationResult) -> Option<DomainError> {
        let projected_after = input.projected_balance_before_cents - input.outflow_cents;
        let outflow_display = DomainError::format_brl_cents(input.outflow_cents);
        let projected_display = DomainError::format_brl_cents(projected_after);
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
            CashValidationResult::CriticalAlert { .. } => {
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

// ── Testes ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── Helpers ──────────────────────────────────────────────────────────────

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn base_input() -> CashRuleInput {
        CashRuleInput {
            title: "Teste".to_string(),
            valid_date: date("2026-06-15"),
            status: TransactionStatus::Previsto,
            priority: PriorityLevel::Media,
            debt_tag: None,
            outflow_cents: 10_000,                 // R$ 100,00
            projected_balance_before_cents: 100_000, // R$ 1.000,00
        }
    }

    // ── Caso 1: Saída com saldo suficiente → Allowed ────────────────────────

    #[test]
    fn saida_com_saldo_confortavel_e_permitida() {
        let input = base_input();
        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        assert!(!result.is_blocked());
        match result {
            CashValidationResult::Allowed { projected_balance_cents } => {
                assert_eq!(projected_balance_cents, 90_000); // 100k - 10k
            }
            _ => panic!("Esperava Allowed, recebeu {:?}", result),
        }
    }

    // ── Caso 2: Saída com saldo baixo → WarningLowBalance ──────────────────

    #[test]
    fn saida_que_deixa_saldo_baixo_gera_warning() {
        let mut input = base_input();
        input.projected_balance_before_cents = 55_000; // R$ 550,00
        input.outflow_cents = 10_000;                   // R$ 100,00
        // Resultado: R$ 450 → abaixo do threshold de R$ 500

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed()); // Warning NÃO bloqueia
        assert!(result.requires_alert());
        assert!(matches!(result, CashValidationResult::WarningLowBalance { .. }));
    }

    #[test]
    fn saldo_exatamente_no_threshold_e_allowed() {
        let mut input = base_input();
        input.projected_balance_before_cents = 60_000; // R$ 600
        input.outflow_cents = 10_000;                   // R$ 100
        // Resultado: R$ 500 = exatamente no threshold

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(matches!(result, CashValidationResult::Allowed { .. }));
    }

    // ── Caso 3: Saída prevista sem saldo → BlockedNegativeBalance ───────────

    #[test]
    fn saida_prevista_sem_saldo_e_bloqueada() {
        let mut input = base_input();
        input.projected_balance_before_cents = 5_000;  // R$ 50
        input.outflow_cents = 10_000;                   // R$ 100
        // Resultado: -R$ 50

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
            _ => panic!("Esperava BlockedNegativeBalance, recebeu {:?}", result),
        }
    }

    // ── Caso 4: Saída condicionada → SkippedNotInBaseFlow ──────────────────

    #[test]
    fn saida_condicionada_nao_entra_no_fluxo() {
        let mut input = base_input();
        input.status = TransactionStatus::Condicionado;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        assert!(matches!(result, CashValidationResult::SkippedNotInBaseFlow));
    }

    #[test]
    fn rascunho_ia_nao_entra_no_fluxo() {
        let mut input = base_input();
        input.status = TransactionStatus::RascunhoIa;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(matches!(result, CashValidationResult::SkippedNotInBaseFlow));
    }

    #[test]
    fn shadow_only_nao_entra_no_fluxo() {
        let mut input = base_input();
        input.status = TransactionStatus::ShadowOnly;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(matches!(result, CashValidationResult::SkippedNotInBaseFlow));
    }

    // ── Caso 5: Saída estratégica → RouteToScenario ────────────────────────

    #[test]
    fn saida_estrategica_sem_saldo_vai_para_cenario() {
        let mut input = base_input();
        input.priority = PriorityLevel::Estrategica;
        input.projected_balance_before_cents = 5_000;
        input.outflow_cents = 10_000;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_blocked());
        assert!(matches!(result, CashValidationResult::RouteToScenario { .. }));
    }

    #[test]
    fn saida_estrategica_com_saldo_suficiente_e_permitida() {
        let mut input = base_input();
        input.priority = PriorityLevel::Estrategica;
        // Com saldo suficiente, não redireciona para cenário

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
    }

    // ── Caso 6: Saída crítica sem caixa → CriticalAlert ─────────────────────

    #[test]
    fn saida_critica_sem_caixa_gera_alerta_maximo() {
        let mut input = base_input();
        input.title = "JVeiga entrada 1/2".to_string();
        input.priority = PriorityLevel::Critica;
        input.projected_balance_before_cents = 100_000; // R$ 1.000
        input.outflow_cents = 470_000;                   // R$ 4.700

        let result = CashGoldenRuleValidator::validate(&input);

        // CriticalAlert NÃO bloqueia (é obrigação que não pode ser sacrificada)
        // mas exige ação imediata
        assert!(result.is_allowed());
        assert!(result.requires_alert());
        match result {
            CashValidationResult::CriticalAlert {
                projected_balance_cents,
                deficit_cents,
            } => {
                assert_eq!(projected_balance_cents, -370_000);
                assert_eq!(deficit_cents, 370_000);
            }
            _ => panic!("Esperava CriticalAlert, recebeu {:?}", result),
        }
    }

    #[test]
    fn saida_critica_com_saldo_e_permitida_normalmente() {
        let mut input = base_input();
        input.priority = PriorityLevel::Critica;
        // Com saldo suficiente, não gera alerta

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(matches!(result, CashValidationResult::Allowed { .. }));
    }

    // ── Isenções: dívida / atraso / passivo ─────────────────────────────────

    #[test]
    fn em_aberto_estrategico_e_isento() {
        let mut input = base_input();
        input.status = TransactionStatus::EmAbertoEstrategico;
        input.projected_balance_before_cents = 0; // Sem saldo

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        assert!(matches!(
            result,
            CashValidationResult::ExemptDebtOrControlled { .. }
        ));
    }

    #[test]
    fn a_negociar_e_isento() {
        let mut input = base_input();
        input.status = TransactionStatus::ANegociar;
        input.projected_balance_before_cents = 0;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        match result {
            CashValidationResult::ExemptDebtOrControlled {
                exemption_reason, ..
            } => {
                assert!(matches!(exemption_reason, ExemptionReason::PassivoEmNegociacao));
            }
            _ => panic!("Esperava ExemptDebtOrControlled"),
        }
    }

    #[test]
    fn debt_tag_divida_pf_e_isento_mesmo_sem_saldo() {
        let mut input = base_input();
        input.debt_tag = Some(DebtTag::DividaPf);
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
                    ExemptionReason::DebtTag(tag) => assert_eq!(tag, "divida_pf"),
                    _ => panic!("Esperava DebtTag"),
                }
            }
            _ => panic!("Esperava ExemptDebtOrControlled"),
        }
    }

    #[test]
    fn debt_tag_financiamento_e_isento() {
        let mut input = base_input();
        input.debt_tag = Some(DebtTag::Financiamento);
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
    fn outflow_zero_e_permitido() {
        let mut input = base_input();
        input.outflow_cents = 0;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(matches!(result, CashValidationResult::Allowed { .. }));
    }

    #[test]
    fn saldo_exatamente_zero_apos_transacao_gera_warning() {
        let mut input = base_input();
        input.projected_balance_before_cents = 10_000; // R$ 100
        input.outflow_cents = 10_000;                   // R$ 100
        // Resultado: R$ 0 — não negativo, mas abaixo do threshold

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_allowed());
        assert!(matches!(result, CashValidationResult::WarningLowBalance { .. }));
    }

    #[test]
    fn prioridade_alta_sem_saldo_e_bloqueada() {
        let mut input = base_input();
        input.priority = PriorityLevel::Alta;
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
    fn prioridade_baixa_sem_saldo_e_bloqueada() {
        let mut input = base_input();
        input.priority = PriorityLevel::Baixa;
        input.projected_balance_before_cents = 5_000;
        input.outflow_cents = 10_000;

        let result = CashGoldenRuleValidator::validate(&input);

        assert!(result.is_blocked());
    }

    // ── to_domain_error ─────────────────────────────────────────────────────

    #[test]
    fn blocked_gera_domain_error() {
        let mut input = base_input();
        input.projected_balance_before_cents = 5_000;
        input.outflow_cents = 10_000;

        let result = CashGoldenRuleValidator::validate(&input);
        let error = CashGoldenRuleValidator::to_domain_error(&input, &result);

        assert!(error.is_some());
        let err = error.unwrap();
        let msg = err.to_string();
        assert!(msg.contains("Regra de Ouro"));
        assert!(msg.contains("Teste")); // título
    }

    #[test]
    fn critical_gera_domain_error_com_alerta_maximo() {
        let mut input = base_input();
        input.priority = PriorityLevel::Critica;
        input.projected_balance_before_cents = 5_000;
        input.outflow_cents = 10_000;

        let result = CashGoldenRuleValidator::validate(&input);
        let error = CashGoldenRuleValidator::to_domain_error(&input, &result);

        assert!(error.is_some());
        let msg = error.unwrap().to_string();
        assert!(msg.contains("ALERTA MÁXIMO"));
    }

    #[test]
    fn allowed_nao_gera_domain_error() {
        let input = base_input();
        let result = CashGoldenRuleValidator::validate(&input);
        let error = CashGoldenRuleValidator::to_domain_error(&input, &result);

        assert!(error.is_none());
    }

    // ── Formatação BRL ──────────────────────────────────────────────────────

    #[test]
    fn formato_brl_centavos() {
        assert_eq!(DomainError::format_brl_cents(0), "0,00");
        assert_eq!(DomainError::format_brl_cents(1), "0,01");
        assert_eq!(DomainError::format_brl_cents(100), "1,00");
        assert_eq!(DomainError::format_brl_cents(24_990), "249,90");
        assert_eq!(DomainError::format_brl_cents(140_000), "1.400,00");
        assert_eq!(DomainError::format_brl_cents(470_000), "4.700,00");
        assert_eq!(DomainError::format_brl_cents(1_400_000), "14.000,00");
        assert_eq!(DomainError::format_brl_cents(-370_000), "-3.700,00");
    }

    // ── Todos os status que entram no fluxo base são validados ──────────────

    #[test]
    fn todos_status_do_fluxo_base_sao_validados() {
        let base_statuses = vec![
            TransactionStatus::Realizado,
            TransactionStatus::Previsto,
            TransactionStatus::Programado,
            TransactionStatus::Planejado,
            TransactionStatus::Estimado,
            TransactionStatus::Recorrente,
        ];

        for status in base_statuses {
            let input = CashRuleInput {
                title: format!("Teste {:?}", status),
                valid_date: date("2026-06-15"),
                status,
                priority: PriorityLevel::Media,
                debt_tag: None,
                outflow_cents: 200_000,              // R$ 2.000
                projected_balance_before_cents: 100_000, // R$ 1.000
            };

            let result = CashGoldenRuleValidator::validate(&input);

            // Todas devem ser bloqueadas (saldo insuficiente, prioridade média)
            assert!(
                result.is_blocked(),
                "Status {:?} deveria ser bloqueado com saldo insuficiente",
                input.title
            );
        }
    }
}
