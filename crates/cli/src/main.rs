use clap::{Parser, Subcommand};
use finance_infrastructure::{config::AppConfig, db::pool::connect};
use sqlx::Row;

#[derive(Parser)]
#[command(name = "finance-os")]
#[command(about = "CLI Finance OS")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Health,
    Import { path: String },
    CashflowDaily,
    Seed,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Health => println!("finance-os cli ok"),
        Commands::Import { path } => println!("import preview: {path}"),
        Commands::CashflowDaily => println!("cashflow daily: TODO"),
        Commands::Seed => {
            run_seed().await?;
        }
    }

    Ok(())
}

struct AccountSeed {
    code: &'static str,
    name: &'static str,
    type_str: &'static str,
    parent_code: Option<&'static str>,
}

async fn run_seed() -> anyhow::Result<()> {
    let config = AppConfig::from_env()?;
    let pool = connect(&config.database_url).await?;

    println!("Seeding database using connection: {}", config.database_url);

    // 1. Get or create a default workspace
    let row = sqlx::query("SELECT id FROM workspaces ORDER BY created_at LIMIT 1")
        .fetch_optional(&pool)
        .await?;

    let workspace_id = match row {
        Some(r) => {
            let id: uuid::Uuid = r.get("id");
            println!("Using existing workspace: {}", id);
            id
        }
        None => {
            let id = uuid::Uuid::new_v4();
            sqlx::query(
                "INSERT INTO workspaces (id, name, currency, timezone) VALUES ($1, $2, $3, $4)",
            )
            .bind(id)
            .bind("Default Workspace")
            .bind("BRL")
            .bind("America/Sao_Paulo")
            .execute(&pool)
            .await?;
            println!("Created default workspace: {}", id);
            id
        }
    };

    // 2. Define standard account seeds
    let seeds = vec![
        // Root accounts
        AccountSeed {
            code: "assets",
            name: "Ativos",
            type_str: "asset",
            parent_code: None,
        },
        AccountSeed {
            code: "liabilities",
            name: "Passivos",
            type_str: "liability",
            parent_code: None,
        },
        AccountSeed {
            code: "income",
            name: "Receitas",
            type_str: "income",
            parent_code: None,
        },
        AccountSeed {
            code: "expense",
            name: "Despesas",
            type_str: "expense",
            parent_code: None,
        },
        AccountSeed {
            code: "equity",
            name: "Patrimônio Líquido",
            type_str: "equity",
            parent_code: None,
        },
        // Children of assets
        AccountSeed {
            code: "assets.cash",
            name: "Caixa",
            type_str: "asset",
            parent_code: Some("assets"),
        },
        AccountSeed {
            code: "assets.bank_pf",
            name: "Banco PF",
            type_str: "asset",
            parent_code: Some("assets"),
        },
        AccountSeed {
            code: "assets.bank_pj",
            name: "Banco PJ",
            type_str: "asset",
            parent_code: Some("assets"),
        },
        AccountSeed {
            code: "assets.receivable_pj",
            name: "Recebível PJ",
            type_str: "asset",
            parent_code: Some("assets"),
        },
        // Children of liabilities
        AccountSeed {
            code: "liabilities.das_payable",
            name: "DAS a Pagar",
            type_str: "liability",
            parent_code: Some("liabilities"),
        },
        AccountSeed {
            code: "liabilities.inss_payable",
            name: "INSS a Pagar",
            type_str: "liability",
            parent_code: Some("liabilities"),
        },
        AccountSeed {
            code: "liabilities.contadev_payable",
            name: "Contabilidade a Pagar",
            type_str: "liability",
            parent_code: Some("liabilities"),
        },
        // Children of income
        AccountSeed {
            code: "income.pj_gross",
            name: "Faturamento PJ",
            type_str: "income",
            parent_code: Some("income"),
        },
        AccountSeed {
            code: "income.hotel_pf",
            name: "Hospedagem PF",
            type_str: "income",
            parent_code: Some("income"),
        },
        // Children of expense
        AccountSeed {
            code: "expense.transport",
            name: "Transporte",
            type_str: "expense",
            parent_code: Some("expense"),
        },
        AccountSeed {
            code: "expense.food",
            name: "Alimentação",
            type_str: "expense",
            parent_code: Some("expense"),
        },
        AccountSeed {
            code: "expense.rent",
            name: "Aluguel",
            type_str: "expense",
            parent_code: Some("expense"),
        },
        AccountSeed {
            code: "expense.operational_pj",
            name: "Operacional PJ",
            type_str: "expense",
            parent_code: Some("expense"),
        },
        AccountSeed {
            code: "expense.leisure",
            name: "Lazer",
            type_str: "expense",
            parent_code: Some("expense"),
        },
        // Children of equity
        AccountSeed {
            code: "equity.initial_balance",
            name: "Saldo Inicial",
            type_str: "equity",
            parent_code: Some("equity"),
        },
    ];

    // 3. Insert seeds
    let mut code_to_id = std::collections::HashMap::new();

    for seed in seeds {
        let existing = sqlx::query("SELECT id FROM accounts WHERE workspace_id = $1 AND code = $2")
            .bind(workspace_id)
            .bind(seed.code)
            .fetch_optional(&pool)
            .await?;

        let id = match existing {
            Some(row) => {
                let existing_id: uuid::Uuid = row.get("id");
                println!(
                    "Account already exists: {} (ID: {})",
                    seed.code, existing_id
                );
                existing_id
            }
            None => {
                let id = uuid::Uuid::new_v4();
                let parent_id = match seed.parent_code {
                    Some(pc) => Some(*code_to_id.get(pc).ok_or_else(|| {
                        anyhow::anyhow!(
                            "Parent code {} not found in map for seed {}",
                            pc,
                            seed.code
                        )
                    })?),
                    None => None,
                };

                sqlx::query(
                    "INSERT INTO accounts (id, workspace_id, code, name, type, parent_id)
                     VALUES ($1, $2, $3, $4, $5::account_type, $6)",
                )
                .bind(id)
                .bind(workspace_id)
                .bind(seed.code)
                .bind(seed.name)
                .bind(seed.type_str)
                .bind(parent_id)
                .execute(&pool)
                .await?;

                println!("Created account: {} (ID: {})", seed.code, id);
                id
            }
        };

        code_to_id.insert(seed.code, id);
    }

    println!("Database seeding completed successfully!");

    Ok(())
}
