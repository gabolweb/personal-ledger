mod handlers;
mod router;
mod state;

use finance_infrastructure::{config::AppConfig, db::pool::connect};
use state::AppState;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new("info,tower_http=debug"))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = AppConfig::from_env()?;
    let pool = connect(&config.database_url).await?;

    let app = router::build(AppState { pool });

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;

    tracing::info!("🚀 Finance OS ready at {}", config.bind_addr);

    axum::serve(listener, app).await?;

    Ok(())
}
