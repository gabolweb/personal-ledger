use clap::{Parser, Subcommand};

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
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Commands::Health => println!("finance-os cli ok"),
        Commands::Import { path } => println!("import preview: {path}"),
        Commands::CashflowDaily => println!("cashflow daily: TODO"),
    }
}
