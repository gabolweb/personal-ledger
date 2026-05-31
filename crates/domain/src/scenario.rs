use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioStatus {
    Draft,
    Simulated,
    Risky,
    Approved,
    Merged,
    Discarded,
    RolledBack,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecurrenceFrequency {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettlementStrategy {
    Immediate,
    Installments {
        count: u32,
        interval_months: u32,
    },
    Recurring {
        frequency: RecurrenceFrequency,
        until: Option<NaiveDate>,
    },
    Conditional {
        condition: String,
        confidence: Option<f32>,
    },
    ProbabilityWeighted {
        probability: f32,
    },
    DebtRenegotiation {
        original_amount_cents: i64,
        negotiated_amount_cents: i64,
        installments: u32,
    },
    PartialPayment {
        paid_amount_cents: i64,
        remaining_amount_cents: i64,
    },
    Provisioned {
        start_date: NaiveDate,
        target_date: NaiveDate,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioEvent {
    pub title: String,
    pub amount_cents: i64,
    pub event_date: NaiveDate,
    pub strategy: SettlementStrategy,
    pub is_income: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectedCashImpact {
    pub date: NaiveDate,
    pub amount_cents: i64,
    pub description: String,
    pub is_income: bool,
}

impl ScenarioEvent {
    pub fn expand_impacts(&self) -> Vec<ProjectedCashImpact> {
        match &self.strategy {
            SettlementStrategy::Immediate => {
                vec![ProjectedCashImpact {
                    date: self.event_date,
                    amount_cents: self.amount_cents,
                    description: self.title.clone(),
                    is_income: self.is_income,
                }]
            }
            SettlementStrategy::Installments { count, interval_months } => {
                let mut impacts = Vec::new();
                let installment_amount = self.amount_cents / (*count as i64);
                let remainder = self.amount_cents % (*count as i64);

                for i in 0..*count {
                    let mut current_date = self.event_date;
                    // Simplistic month addition (doesn't handle end-of-month perfectly but good for MVP)
                    if i > 0 {
                        current_date = current_date + chrono::Months::new(*interval_months * i);
                    }

                    // Add remainder to the first installment
                    let amount = if i == 0 { installment_amount + remainder } else { installment_amount };

                    impacts.push(ProjectedCashImpact {
                        date: current_date,
                        amount_cents: amount,
                        description: format!("{} ({}/{})", self.title, i + 1, count),
                        is_income: self.is_income,
                    });
                }
                impacts
            }
            SettlementStrategy::Recurring { frequency, until } => {
                let mut impacts = Vec::new();
                let mut current_date = self.event_date;
                let mut iter = 1;

                loop {
                    if let Some(end_date) = until {
                        if current_date > *end_date {
                            break;
                        }
                    } else if iter > 120 { 
                        // Safety bound: max 120 iterations (10 years monthly) if `until` is missing
                        break;
                    }

                    impacts.push(ProjectedCashImpact {
                        date: current_date,
                        amount_cents: self.amount_cents,
                        description: format!("{} (#{})", self.title, iter),
                        is_income: self.is_income,
                    });

                    current_date = match frequency {
                        RecurrenceFrequency::Daily => current_date + chrono::Days::new(1),
                        RecurrenceFrequency::Weekly => current_date + chrono::Days::new(7),
                        RecurrenceFrequency::Monthly => current_date + chrono::Months::new(1),
                        RecurrenceFrequency::Yearly => current_date + chrono::Months::new(12),
                    };
                    iter += 1;
                }
                impacts
            }
            SettlementStrategy::PartialPayment { paid_amount_cents, remaining_amount_cents } => {
                // Generates immediate impact for the paid part, and delays the remaining part (could be customized)
                vec![
                    ProjectedCashImpact {
                        date: self.event_date,
                        amount_cents: *paid_amount_cents,
                        description: format!("{} (Partial Payment)", self.title),
                        is_income: self.is_income,
                    },
                    // The remaining amount is treated as conditionally pending or projected 30 days ahead
                    ProjectedCashImpact {
                        date: self.event_date + chrono::Days::new(30),
                        amount_cents: *remaining_amount_cents,
                        description: format!("{} (Remaining Balance)", self.title),
                        is_income: self.is_income,
                    }
                ]
            }
            // Other complex strategies fallback to immediate for now
            _ => vec![ProjectedCashImpact {
                date: self.event_date,
                amount_cents: self.amount_cents,
                description: format!("{} (Fallback to Immediate)", self.title),
                is_income: self.is_income,
            }],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulationResult {
    pub breaks_balance: bool,
    pub break_date: Option<NaiveDate>,
    pub break_amount_cents: Option<i64>,
}
