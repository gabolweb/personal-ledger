use crate::ports::{CashflowRepository, CashflowRow};
use chrono::NaiveDate;
use finance_domain::{is_cash_inflow, CashStatus, DailyCashflow};
use std::collections::BTreeMap;
use uuid::Uuid;

pub struct CashflowQueryService<R: CashflowRepository> {
    repository: R,
}

impl<R: CashflowRepository> CashflowQueryService<R> {
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn get_daily_cashflow(
        &self,
        workspace_id: Uuid,
        start: NaiveDate,
        end: NaiveDate,
        initial_balance_cents: i64,
    ) -> anyhow::Result<Vec<DailyCashflow>> {
        let rows: Vec<CashflowRow> = self
            .repository
            .fetch_cashflow_rows(workspace_id, start, end)
            .await?;

        let mut daily_map: BTreeMap<NaiveDate, (i64, i64)> = BTreeMap::new();

        for row in rows {
            let entry = daily_map.entry(row.valid_date).or_insert((0, 0));

            if is_cash_inflow(&row.account_type, &row.direction) {
                entry.0 += row.amount_cents;
            } else {
                entry.1 += row.amount_cents;
            }
        }

        let mut accumulated = initial_balance_cents;
        let mut result = Vec::with_capacity(daily_map.len());

        for (date, (inflow_cents, outflow_cents)) in daily_map {
            let daily_balance_cents = inflow_cents - outflow_cents;
            accumulated += daily_balance_cents;

            let status = CashStatus::from_accumulated(accumulated);

            result.push(DailyCashflow {
                date,
                inflow_cents,
                outflow_cents,
                daily_balance_cents,
                accumulated_balance_cents: accumulated,
                status,
            });
        }
        Ok(result)
    }
}

// ─── Testes ──────────────────────────────────────────────────────────────────
//
// Usamos um `InMemoryCashflowRepository` — não precisa de banco.
// O service não sabe a diferença: ele só conhece o trait.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{CashflowRepository, CashflowRow};
    use async_trait::async_trait;
    use chrono::NaiveDate;
    use finance_domain::{AccountType, CashStatus, LedgerDirection};
    use uuid::Uuid;

    // ── Helpers ───────────────────────────────────────────────────────────────

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn income_row(valid_date: NaiveDate, amount_cents: i64) -> CashflowRow {
        CashflowRow {
            valid_date,
            direction: LedgerDirection::Credit,
            amount_cents,
            account_type: AccountType::Income,
        }
    }

    fn expense_row(valid_date: NaiveDate, amount_cents: i64) -> CashflowRow {
        CashflowRow {
            valid_date,
            direction: LedgerDirection::Debit,
            amount_cents,
            account_type: AccountType::Expense,
        }
    }

    fn asset_debit_row(valid_date: NaiveDate, amount_cents: i64) -> CashflowRow {
        CashflowRow {
            valid_date,
            direction: LedgerDirection::Debit,
            amount_cents,
            account_type: AccountType::Asset,
        }
    }

    fn asset_credit_row(valid_date: NaiveDate, amount_cents: i64) -> CashflowRow {
        CashflowRow {
            valid_date,
            direction: LedgerDirection::Credit,
            amount_cents,
            account_type: AccountType::Asset,
        }
    }

    // ── Mock do repositório ───────────────────────────────────────────────────

    struct InMemoryCashflowRepository {
        rows: Vec<CashflowRow>,
    }

    #[async_trait]
    impl CashflowRepository for InMemoryCashflowRepository {
        async fn fetch_cashflow_rows(
            &self,
            _workspace_id: Uuid,
            _start: NaiveDate,
            _end: NaiveDate,
        ) -> anyhow::Result<Vec<CashflowRow>> {
            // Devolve todos os rows configurados — sem filtro real.
            // Os testes controlam quais rows existem.
            let rows = self
                .rows
                .iter()
                .map(|r| CashflowRow {
                    valid_date: r.valid_date,
                    direction: r.direction.clone(),
                    amount_cents: r.amount_cents,
                    account_type: r.account_type.clone(),
                })
                .collect();
            Ok(rows)
        }
    }

    fn service(rows: Vec<CashflowRow>) -> CashflowQueryService<InMemoryCashflowRepository> {
        CashflowQueryService::new(InMemoryCashflowRepository { rows })
    }

    fn any_workspace() -> Uuid {
        Uuid::nil()
    }

    // ── Testes ────────────────────────────────────────────────────────────────

    /// Happy path: receita num dia e despesa no outro.
    /// Verifica data, inflow, outflow, saldo diário e acumulado.
    #[tokio::test]
    async fn happy_path_receita_e_despesa_em_dias_distintos() {
        let rows = vec![
            income_row(date("2026-06-01"), 140_000), // R$ 1.400 entrou
            expense_row(date("2026-06-02"), 24_990), // R$ 249,90 saiu
        ];
        let result = service(rows)
            .get_daily_cashflow(any_workspace(), date("2026-06-01"), date("2026-06-02"), 0)
            .await
            .unwrap();

        assert_eq!(result.len(), 2);

        // Dia 1: só entrada
        let d1 = &result[0];
        assert_eq!(d1.date, date("2026-06-01"));
        assert_eq!(d1.inflow_cents, 140_000);
        assert_eq!(d1.outflow_cents, 0);
        assert_eq!(d1.daily_balance_cents, 140_000);
        assert_eq!(d1.accumulated_balance_cents, 140_000);
        assert!(matches!(d1.status, CashStatus::Ok));

        // Dia 2: só saída
        let d2 = &result[1];
        assert_eq!(d2.date, date("2026-06-02"));
        assert_eq!(d2.inflow_cents, 0);
        assert_eq!(d2.outflow_cents, 24_990);
        assert_eq!(d2.daily_balance_cents, -24_990);
        assert_eq!(d2.accumulated_balance_cents, 115_010);
        assert!(matches!(d2.status, CashStatus::Ok));
    }

    /// Saldo acumulado carrega o initial_balance_cents corretamente.
    #[tokio::test]
    async fn saldo_inicial_influencia_acumulado() {
        let rows = vec![expense_row(date("2026-06-01"), 10_000)];
        let result = service(rows)
            .get_daily_cashflow(
                any_workspace(),
                date("2026-06-01"),
                date("2026-06-01"),
                50_000,
            )
            .await
            .unwrap();

        let d = &result[0];
        assert_eq!(d.accumulated_balance_cents, 40_000); // 50k - 10k = 40k
        assert!(matches!(d.status, CashStatus::Aperto));
    }

    /// Múltiplos lançamentos no mesmo dia somam corretamente.
    #[tokio::test]
    async fn multiplos_lancamentos_no_mesmo_dia_sao_somados() {
        let rows = vec![
            income_row(date("2026-06-15"), 140_000),
            expense_row(date("2026-06-15"), 24_990),
            expense_row(date("2026-06-15"), 100_000),
        ];
        let result = service(rows)
            .get_daily_cashflow(any_workspace(), date("2026-06-15"), date("2026-06-15"), 0)
            .await
            .unwrap();

        assert_eq!(result.len(), 1);
        let d = &result[0];
        assert_eq!(d.inflow_cents, 140_000);
        assert_eq!(d.outflow_cents, 124_990); // 24.990 + 100.000
        assert_eq!(d.daily_balance_cents, 15_010);
    }

    /// asset debit = entrada em caixa (transferência recebida / saque a favor)
    #[tokio::test]
    async fn asset_debit_e_tratado_como_entrada() {
        let rows = vec![asset_debit_row(date("2026-06-01"), 50_000)];
        let result = service(rows)
            .get_daily_cashflow(any_workspace(), date("2026-06-01"), date("2026-06-01"), 0)
            .await
            .unwrap();

        let d = &result[0];
        assert_eq!(d.inflow_cents, 50_000);
        assert_eq!(d.outflow_cents, 0);
    }

    /// asset credit = saída de caixa (pagamento de conta bancária)
    #[tokio::test]
    async fn asset_credit_e_tratado_como_saida() {
        let rows = vec![asset_credit_row(date("2026-06-01"), 50_000)];
        let result = service(rows)
            .get_daily_cashflow(any_workspace(), date("2026-06-01"), date("2026-06-01"), 0)
            .await
            .unwrap();

        let d = &result[0];
        assert_eq!(d.inflow_cents, 0);
        assert_eq!(d.outflow_cents, 50_000);
    }

    /// Banco vazio = Vec vazio, sem erro.
    #[tokio::test]
    async fn periodo_sem_lancamentos_retorna_vazio() {
        let result = service(vec![])
            .get_daily_cashflow(any_workspace(), date("2026-06-01"), date("2026-06-30"), 0)
            .await
            .unwrap();

        assert!(result.is_empty());
    }

    // ── Status: todas as faixas ───────────────────────────────────────────────

    #[tokio::test]
    async fn status_ok_com_saldo_confortavel() {
        let rows = vec![income_row(date("2026-06-01"), 200_000)];
        let result = service(rows)
            .get_daily_cashflow(any_workspace(), date("2026-06-01"), date("2026-06-01"), 0)
            .await
            .unwrap();
        assert!(matches!(result[0].status, CashStatus::Ok));
    }

    #[tokio::test]
    async fn status_aperto_com_saldo_baixo() {
        // 5.000 = limite inferior de APERTO
        let rows = vec![income_row(date("2026-06-01"), 5_000)];
        let result = service(rows)
            .get_daily_cashflow(any_workspace(), date("2026-06-01"), date("2026-06-01"), 0)
            .await
            .unwrap();
        assert!(matches!(result[0].status, CashStatus::Aperto));
    }

    #[tokio::test]
    async fn status_risco_com_saldo_proximo_de_zero() {
        // 4.999 = limite superior de RISCO
        let rows = vec![income_row(date("2026-06-01"), 4_999)];
        let result = service(rows)
            .get_daily_cashflow(any_workspace(), date("2026-06-01"), date("2026-06-01"), 0)
            .await
            .unwrap();
        assert!(matches!(result[0].status, CashStatus::Risco));
    }

    #[tokio::test]
    async fn status_quebra_com_saldo_negativo() {
        // Gasta mais do que tem → accumulated negativo
        let rows = vec![expense_row(date("2026-06-20"), 470_000)];
        let result = service(rows)
            .get_daily_cashflow(
                any_workspace(),
                date("2026-06-20"),
                date("2026-06-20"),
                100_000,
            )
            .await
            .unwrap();

        let d = &result[0];
        assert_eq!(d.accumulated_balance_cents, -370_000);
        assert!(matches!(d.status, CashStatus::Quebra));
    }

    /// Ordem dos dias no resultado deve ser crescente (BTreeMap garante isso).
    #[tokio::test]
    async fn resultado_ordenado_por_data_crescente() {
        let rows = vec![
            expense_row(date("2026-06-30"), 1_000),
            expense_row(date("2026-06-01"), 1_000),
            expense_row(date("2026-06-15"), 1_000),
        ];
        let result = service(rows)
            .get_daily_cashflow(any_workspace(), date("2026-06-01"), date("2026-06-30"), 0)
            .await
            .unwrap();

        assert_eq!(result[0].date, date("2026-06-01"));
        assert_eq!(result[1].date, date("2026-06-15"));
        assert_eq!(result[2].date, date("2026-06-30"));
    }

    /// Saldo acumulado deve ser um running total real entre os dias.
    #[tokio::test]
    async fn acumulado_e_running_total_entre_dias() {
        let rows = vec![
            income_row(date("2026-06-01"), 100_000), // + 100k  → acc = 100k
            expense_row(date("2026-06-02"), 60_000), // - 60k   → acc = 40k
            expense_row(date("2026-06-03"), 45_000), // - 45k   → acc = -5k (QUEBRA)
        ];
        let result = service(rows)
            .get_daily_cashflow(any_workspace(), date("2026-06-01"), date("2026-06-03"), 0)
            .await
            .unwrap();

        assert_eq!(result[0].accumulated_balance_cents, 100_000);
        assert_eq!(result[1].accumulated_balance_cents, 40_000);
        assert_eq!(result[2].accumulated_balance_cents, -5_000);
        assert!(matches!(result[2].status, CashStatus::Quebra));
    }
}
