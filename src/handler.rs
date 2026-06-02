use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Json},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::RwLock;

use crate::request::{QueryParams, TdxClient};

pub struct CacheEntry {
    pub data: Vec<BusNearStop>,
    pub expires_at: Instant,
    pub update_time: String,
    pub ttl_seconds: i32,
}

pub struct AppState {
    pub tdx: TdxClient,
    pub cache: RwLock<HashMap<(String, String), CacheEntry>>,
}

#[derive(Serialize, Clone)]
pub struct BusNearStop {
    pub plate_numb: String,
    pub direction: u8,
    pub stop_name_zh: String,
    pub stop_name_en: String,
    pub stop_sequence: u32,
    pub bus_status: u8,
}

#[derive(Serialize)]
pub struct RoutesResponse {
    pub city: String,
    pub route: String,
    pub update_time: String,
    pub ttl_seconds: i32,
    pub buses: Vec<BusNearStop>,
}

#[derive(Deserialize)]
pub struct RoutesQuery {
    pub city: String,
    pub route: String,
}

pub async fn get_routes(
    State(state): State<Arc<AppState>>,
    Query(q): Query<RoutesQuery>,
) -> impl IntoResponse {
    let key = (q.city.to_lowercase(), q.route.to_lowercase());

    {
        let cache = state.cache.read().await;
        if let Some(entry) = cache.get(&key) {
            if entry.expires_at > Instant::now() {
                return Json(RoutesResponse {
                    city: q.city,
                    route: q.route,
                    update_time: entry.update_time.clone(),
                    ttl_seconds: entry.ttl_seconds,
                    buses: entry.data.clone(),
                })
                .into_response();
            }
        }
    }

    match state
        .tdx
        .real_time_near_stop_route(&key.0, &key.1, &QueryParams::json())
        .await
    {
        Err(_) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({"error": "upstream TDX request failed"})),
        )
            .into_response(),

        Ok(wrapper) => {
            let buses: Vec<BusNearStop> = wrapper
                .bus_info
                .into_iter()
                .map(|a| BusNearStop {
                    plate_numb: a.plate_numb,
                    direction: a.direction,
                    stop_name_zh: a.stop_name.zh_tw,
                    stop_name_en: a.stop_name.en,
                    stop_sequence: a.stop_sequence,
                    bus_status: a.bus_status,
                })
                .collect();

            let ttl = wrapper.update_interval.max(15);
            let update_time = wrapper.update_time.clone();

            {
                let mut cache = state.cache.write().await;
                cache.insert(
                    key,
                    CacheEntry {
                        data: buses.clone(),
                        expires_at: Instant::now() + Duration::from_secs(ttl as u64),
                        update_time: update_time.clone(),
                        ttl_seconds: ttl,
                    },
                );
            }

            Json(RoutesResponse {
                city: q.city,
                route: q.route,
                update_time,
                ttl_seconds: ttl,
                buses,
            })
            .into_response()
        }
    }
}
