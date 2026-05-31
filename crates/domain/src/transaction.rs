use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TransactionStatus {
    Realizado,
    Previsto,
    Programado,
    Planejado,
    Estimado,
    Recorrente,
    Condicionado,
    ANegociar,
    EmAbertoEstrategico,
    RascunhoIa,
    ShadowOnly,
}

impl TransactionStatus {
    pub fn enter_base_cashflow(&self) -> bool {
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
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PriorityLevel {
    Critica,
    Alta,
    Media,
    Baixa,
    Estrategica,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: Uuid,
    pub title: String,
    pub category: String,
    pub status: TransactionStatus,
    pub priority: PriorityLevel,
    pub valid_date: NaiveDate,
}
