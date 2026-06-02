use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Json},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::RwLock;

use crate::request::{N1Data, QueryParams, TdxClient};

// ── City code helpers ────────────────────────────────────────────────────────

/// Maps the client's city code (uppercase) to TDX city name(s).
/// Returns two names only for the combined TPE_NWT code.
fn city_code_to_tdx(code: &str) -> Vec<&'static str> {
    match code {
        "TPE"     => vec!["Taipei"],
        "NWT"     => vec!["NewTaipei"],
        "TPE_NWT" => vec!["Taipei", "NewTaipei"],
        "KEL"     => vec!["Keelung"],
        "TYN"     => vec!["Taoyuan"],
        "HSZ"     => vec!["Hsinchu"],
        "HSQ"     => vec!["HsinchuCounty"],
        "MIA"     => vec!["MiaoliCounty"],
        "TXG"     => vec!["Taichung"],
        "CHA"     => vec!["ChanghuaCounty"],
        "NAN"     => vec!["NantouCounty"],
        "YUN"     => vec!["YunlinCounty"],
        "CYI"     => vec!["Chiayi"],
        "CYQ"     => vec!["ChiayiCounty"],
        "TNN"     => vec!["Tainan"],
        "KHH"     => vec!["Kaohsiung"],
        "PIF"     => vec!["PingtungCounty"],
        "ILA"     => vec!["YilanCounty"],
        "HUA"     => vec!["HualienCounty"],
        "TTT"     => vec!["TaitungCounty"],
        "PEN"     => vec!["PenghuCounty"],
        "KIN"     => vec!["KinmenCounty"],
        "LJN"     => vec!["LienchiangCounty"],
        _         => vec![],
    }
}

/// Fallback: maps TDX city name → our city code when StopOfRoute.CityCode is absent.
fn tdx_name_to_code(tdx_name: &str) -> &'static str {
    match tdx_name {
        "Taipei"           => "TPE",
        "NewTaipei"        => "NWT",
        "Keelung"          => "KEL",
        "Taoyuan"          => "TYN",
        "Hsinchu"          => "HSZ",
        "HsinchuCounty"    => "HSQ",
        "MiaoliCounty"     => "MIA",
        "Taichung"         => "TXG",
        "ChanghuaCounty"   => "CHA",
        "NantouCounty"     => "NAN",
        "YunlinCounty"     => "YUN",
        "Chiayi"           => "CYI",
        "ChiayiCounty"     => "CYQ",
        "Tainan"           => "TNN",
        "Kaohsiung"        => "KHH",
        "PingtungCounty"   => "PIF",
        "YilanCounty"      => "ILA",
        "HualienCounty"    => "HUA",
        "TaitungCounty"    => "TTT",
        "PenghuCounty"     => "PEN",
        "KinmenCounty"     => "KIN",
        "LienchiangCounty" => "LJN",
        _                  => "",
    }
}

fn city_code_to_zh(code: &str) -> &'static str {
    match code {
        "TPE"     => "臺北市",
        "NWT"     => "新北市",
        "TPE_NWT" => "台北/新北",
        "KEL"     => "基隆市",
        "TYN"     => "桃園市",
        "HSZ"     => "新竹市",
        "HSQ"     => "新竹縣",
        "MIA"     => "苗栗縣",
        "TXG"     => "臺中市",
        "CHA"     => "彰化縣",
        "NAN"     => "南投縣",
        "YUN"     => "雲林縣",
        "CYI"     => "嘉義市",
        "CYQ"     => "嘉義縣",
        "TNN"     => "臺南市",
        "KHH"     => "高雄市",
        "PIF"     => "屏東縣",
        "ILA"     => "宜蘭縣",
        "HUA"     => "花蓮縣",
        "TTT"     => "臺東縣",
        "PEN"     => "澎湖縣",
        "KIN"     => "金門縣",
        "LJN"     => "連江縣",
        _         => "",
    }
}

// ── Response types ───────────────────────────────────────────────────────────
// Field names match the Android client's ApiRoute / ApiStop / ApiArrival exactly.

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ApiArrival {
    pub status: String,
    pub minutes: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plate_number: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct ApiStop {
    pub name: String,
    pub sequence: u32,
    pub arrivals: Vec<ApiArrival>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ApiRoute {
    pub route_id: String,
    pub route_name: String,
    pub city_code: String,
    pub city_name: String,
    pub departure_stop: String,
    pub destination_stop: String,
    pub direction: u8,
    pub stops: Vec<ApiStop>,
}

// ── Cache ────────────────────────────────────────────────────────────────────

pub struct CacheEntry {
    pub routes: Vec<ApiRoute>,
    pub expires_at: Instant,
}

pub struct AppState {
    pub tdx: TdxClient,
    pub cache: RwLock<HashMap<(String, String), CacheEntry>>,
}

// ── Query params ─────────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct RoutesQuery {
    pub city: String,
    pub route: String,
}

// ── N1 → ApiArrival ──────────────────────────────────────────────────────────

fn n1_to_arrival(n1: &N1Data) -> ApiArrival {
    let (status, minutes) = match n1.estimate_time {
        None      => ("NOT_STARTED", 0),
        Some(t) if t <= 0  => ("AT_STOP", 0),
        Some(t) if t <= 90 => ("ARRIVING", 0),
        Some(t)            => ("MINUTES", t / 60),
    };
    ApiArrival {
        status: status.to_string(),
        minutes,
        plate_number: n1.plate_numb.clone(),
    }
}

// ── Handler ──────────────────────────────────────────────────────────────────

pub async fn get_routes(
    State(state): State<Arc<AppState>>,
    Query(q): Query<RoutesQuery>,
) -> impl IntoResponse {
    let city_code = q.city.to_uppercase();
    let route_lower = q.route.to_lowercase();
    let cache_key = (city_code.clone(), route_lower.clone());

    {
        let cache = state.cache.read().await;
        if let Some(entry) = cache.get(&cache_key) {
            if entry.expires_at > Instant::now() {
                return Json(entry.routes.clone()).into_response();
            }
        }
    }

    let tdx_cities = city_code_to_tdx(&city_code);
    let mut all_routes: Vec<ApiRoute> = Vec::new();
    let mut min_ttl: i32 = 30;
    let mut any_upstream_error = false;

    for &tdx_city in &tdx_cities {
        let n1_params = QueryParams::json();
        let (stop_result, n1_result) = tokio::join!(
            state.tdx.stop_of_route(tdx_city, &route_lower),
            state.tdx.estimated_time_of_arrival_route(tdx_city, &route_lower, &n1_params),
        );

        let stop_entries = match stop_result {
            Err(_) => {
                any_upstream_error = true;
                continue;
            }
            Ok(v) if v.is_empty() => continue,
            Ok(v) => v,
        };

        // Build arrivals lookup keyed by (direction, stop_sequence).
        let mut arrivals_map: HashMap<(u8, u32), Vec<ApiArrival>> = HashMap::new();
        let mut dirs_with_n1: HashSet<u8> = HashSet::new();

        if let Ok(wrapper) = n1_result {
            min_ttl = min_ttl.min(wrapper.update_interval.max(15));
            for n1 in &wrapper.bus_info {
                dirs_with_n1.insert(n1.direction);
                arrivals_map
                    .entry((n1.direction, n1.stop_sequence))
                    .or_default()
                    .push(n1_to_arrival(n1));
            }
            // Sort each stop's arrivals: buses already at stop first, then arriving, then by minutes.
            for v in arrivals_map.values_mut() {
                v.sort_by_key(|a| match a.status.as_str() {
                    "AT_STOP"  => 0i32,
                    "ARRIVING" => 1,
                    "MINUTES"  => 2 + a.minutes,
                    _          => i32::MAX,
                });
            }
        }

        let fallback_code = tdx_name_to_code(tdx_city);

        for entry in stop_entries {
            let route_city_code = entry
                .city_code
                .as_deref()
                .unwrap_or(fallback_code)
                .to_uppercase();
            let zh = city_code_to_zh(&route_city_code);
            let route_city_name = if zh.is_empty() { route_city_code.clone() } else { zh.to_string() };

            // Stops in this direction that have any live N1 data get NO_SERVICE for missing stops;
            // directions with no N1 data at all are NOT_STARTED.
            let has_n1 = dirs_with_n1.contains(&entry.direction);
            let default_status = if has_n1 { "NO_SERVICE" } else { "NOT_STARTED" };

            let stops = entry
                .stops
                .iter()
                .map(|s| {
                    let arrivals = arrivals_map
                        .get(&(entry.direction, s.stop_sequence))
                        .cloned()
                        .unwrap_or_else(|| {
                            vec![ApiArrival {
                                status: default_status.to_string(),
                                minutes: 0,
                                plate_number: None,
                            }]
                        });
                    ApiStop {
                        name: s.stop_name.zh_tw.clone(),
                        sequence: s.stop_sequence,
                        arrivals,
                    }
                })
                .collect();

            all_routes.push(ApiRoute {
                route_id: entry.route_uid.clone(),
                route_name: entry.route_name.zh_tw.clone(),
                city_code: route_city_code,
                city_name: route_city_name,
                departure_stop: entry.departure_stop_name_zh.unwrap_or_default(),
                destination_stop: entry.destination_stop_name_zh.unwrap_or_default(),
                direction: entry.direction,
                stops,
            });
        }
    }

    if all_routes.is_empty() {
        return if any_upstream_error {
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "upstream TDX request failed"})),
            )
                .into_response()
        } else {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"error": "route not found"})),
            )
                .into_response()
        };
    }

    // Sort by city then direction for a deterministic response order.
    all_routes.sort_by(|a, b| a.city_code.cmp(&b.city_code).then(a.direction.cmp(&b.direction)));

    {
        let mut cache = state.cache.write().await;
        cache.insert(
            cache_key,
            CacheEntry {
                routes: all_routes.clone(),
                expires_at: Instant::now() + Duration::from_secs(min_ttl as u64),
            },
        );
    }

    Json(all_routes).into_response()
}
