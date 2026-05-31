use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TransactionStatus {
    Realizado,
    Previsto,
    Programado,
    Planejado,
    Estimado,
    Recorrente,
    Condicionado,
    #[serde(rename = "a_negociar")]
    ANegociar,
    #[serde(rename = "em_aberto_estrategico")]
    EmAbertoEstrategico,
    #[serde(rename = "rascunho_ia")]
    RascunhoIa,
    #[serde(rename = "shadow_only")]
    ShadowOnly,
}

impl TransactionStatus {
    /// Status que entram na projeção base de caixa.
    /// Conforme Seção 5.2 do product.md.
    pub fn enters_base_cashflow(&self) -> bool {
        matches!(
            self,
            Self::Realizado
                | Self::Previsto
                | Self::Programado
                | Self::Planejado
                | Self::Estimado
                | Self::Recorrente
        )
    }

    /// Retorna `true` se o status representa dívida, atraso controlado
    /// ou passivo renegociado — casos que são isentos da Regra de Ouro do Caixa.
    ///
    /// Conforme Seção 5.1 do product.md:
    ///   "exceto se for explicitamente classificada como dívida,
    ///    atraso controlado ou passivo renegociado."
    pub fn is_exempt_from_cash_rule(&self) -> bool {
        matches!(
            self,
            Self::EmAbertoEstrategico // Atraso controlado
                | Self::ANegociar     // Passivo em renegociação
        )
    }

    // Alias legado — mantido para compatibilidade com código existente.
    #[deprecated(note = "use enters_base_cashflow()")]
    pub fn enter_base_cashflow(&self) -> bool {
        self.enters_base_cashflow()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: Uuid,
    pub title: String,
    pub category: String,
    pub status: TransactionStatus,
    pub priority: PriorityLevel,
    pub valid_date: NaiveDate,
    /// Categoria contábil que identifica se é dívida/passivo renegociado.
    /// Exemplos: "divida_pf", "passivo_renegociado", "atraso_controlado".
    pub debt_tag: Option<DebtTag>,
}

/// Classifica transações que representam obrigações especiais
/// isentas da Regra de Ouro do Caixa.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DebtTag {
    /// Dívida PF (ex: Bradesco, Recovery, Claro, Nubank)
    DividaPf,
    /// Passivo renegociado com novo cronograma
    PassivoRenegociado,
    /// Atraso controlado — decisão estratégica de atrasar pagamento
    AtrasoControlado,
    /// Financiamento com parcelas fixas (ex: Caixa, JVeiga)
    Financiamento,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PriorityLevel {
    Critica,
    Alta,
    Media,
    Baixa,
    Estrategica,
}

impl PriorityLevel {
    /// Prioridade estratégica recebe tratamento especial:
    /// em vez de bloquear, é direcionada para cenário alternativo.
    /// Conforme tabela da Seção 5.1: "Saída estratégica atrasável → Entra em cenário alternativo"
    pub fn routes_to_scenario(&self) -> bool {
        matches!(self, Self::Estrategica)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditioned_transaction_should_not_enter_base_cashflow() {
        assert!(!TransactionStatus::Condicionado.enters_base_cashflow());
    }
}

