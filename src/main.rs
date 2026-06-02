mod handler;
mod request;

use std::{collections::HashMap, sync::Arc};

use axum::{routing::get, Router};
use handler::{get_routes, AppState};
use request::TdxClient;
use tokio::{net::TcpListener, sync::RwLock};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    let tdx = TdxClient::new().await?;

    let state = Arc::new(AppState {
        tdx,
        cache: RwLock::new(HashMap::new()),
    });

    let router = Router::new()
        .route("/api/ping", get(ping))
        .route("/routes", get(get_routes))
        .with_state(state);

    let listener = TcpListener::bind("0.0.0.0:3000").await?;
    axum::serve(listener, router).await?;

    Ok(())
}

async fn ping() -> &'static str {
    "pong"
}
