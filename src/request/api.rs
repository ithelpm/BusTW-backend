use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::{
    error::Error,
    time::{Duration, Instant},
};
use tokio::sync::RwLock;

const BASE_URL: &str = "https://tdx.transportdata.tw/api/basic";
const AUTH_URL: &str =
    "https://tdx.transportdata.tw/auth/realms/TDXConnect/protocol/openid-connect/token";

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: u64,
}

struct TokenState {
    access_token: String,
    expires_at: Instant,
}

/// OData query parameters supported by all bus dynamic endpoints.
#[derive(Debug, Default, Serialize)]
pub struct QueryParams {
    #[serde(rename = "$select", skip_serializing_if = "Option::is_none")]
    pub select: Option<String>,
    #[serde(rename = "$filter", skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    #[serde(rename = "$orderby", skip_serializing_if = "Option::is_none")]
    pub orderby: Option<String>,
    #[serde(rename = "$top", skip_serializing_if = "Option::is_none")]
    pub top: Option<u32>,
    #[serde(rename = "$skip", skip_serializing_if = "Option::is_none")]
    pub skip: Option<u32>,
    #[serde(rename = "$format")]
    pub format: String,
}

impl QueryParams {
    pub fn json() -> Self {
        Self {
            format: "JSON".to_string(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BusWrapper<T> {
    pub update_time: String,
    pub update_interval: i32,
    pub src_update_time: String,
    pub src_update_interval: i32,
    pub authority_code: String,
    pub bus_info: Vec<T>,
    pub count: Option<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NameType {
    pub zh_tw: String,
    pub en: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GpsPosition {
    pub position_lon: f64,
    pub position_lat: f64,
    pub geo_hash: Option<String>,
}

/// A1 – real-time bus GPS position (RealTimeByFrequency)
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct A1Data {
    pub plate_numb: String,
    pub operator_id: Option<String>,
    pub route_uid: String,
    pub route_id: String,
    pub route_name: NameType,
    pub direction: u8,
    pub bus_position: GpsPosition,
    pub speed: Option<f64>,
    pub azimuth: Option<f64>,
    pub duty_status: u8,
    pub bus_status: u8,
    pub message_type: u8,
    pub gps_time: String,
    pub trans_time: Option<String>,
    pub src_rec_time: Option<String>,
    pub rec_time: String,
}

/// A2 – real-time bus near-stop data (RealTimeNearStop)
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct A2Data {
    pub plate_numb: String,
    pub operator_id: Option<String>,
    pub route_uid: String,
    pub route_id: String,
    pub route_name: NameType,
    pub direction: u8,
    pub stop_uid: String,
    pub stop_id: String,
    pub stop_name: NameType,
    pub stop_sequence: u32,
    pub message_type: u8,
    pub duty_status: u8,
    pub bus_status: u8,
    pub gps_time: String,
    pub trans_time: Option<String>,
    pub src_rec_time: Option<String>,
    pub rec_time: String,
}

/// N1 – estimated time of arrival (EstimatedTimeOfArrival)
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct N1Data {
    pub plate_numb: Option<String>,
    pub stop_uid: String,
    pub stop_id: String,
    pub stop_name: NameType,
    pub route_uid: String,
    pub route_id: String,
    pub route_name: NameType,
    pub direction: u8,
    /// Seconds until arrival; None means the bus has not been dispatched yet.
    pub estimate_time: Option<i32>,
    pub stop_count_down: Option<i32>,
    pub current_stop: Option<String>,
    pub destination_stop: Option<String>,
    pub stop_sequence: u32,
    pub message_type: u8,
    pub duty_status: u8,
    pub is_last_bus: Option<bool>,
    pub data_time: Option<String>,
    pub trans_time: Option<String>,
    pub src_rec_time: Option<String>,
    pub rec_time: String,
}

/// S1 – static stop list for a route (StopOfRoute).
/// Unlike the real-time endpoints this returns a plain JSON array, not a BusWrapper.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct StopOfRouteEntry {
    pub route_uid: String,
    pub route_name: NameType,
    pub direction: u8,
    pub city_code: Option<String>,
    pub stops: Vec<RouteStop>,
    pub departure_stop_name_zh: Option<String>,
    pub destination_stop_name_zh: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RouteStop {
    pub stop_name: NameType,
    pub stop_sequence: u32,
}

/// TDX API client. Obtain one with [`TdxClient::new`]; it automatically
/// refreshes the OAuth2 token before it expires so the server can run
/// indefinitely without restart.
pub struct TdxClient {
    client: Client,
    client_id: String,
    client_secret: String,
    token: RwLock<TokenState>,
}

async fn fetch_token(
    client: &Client,
    client_id: &str,
    client_secret: &str,
) -> Result<TokenResponse, reqwest::Error> {
    client
        .post(AUTH_URL)
        .form(&[
            ("grant_type", "client_credentials"),
            ("client_id", client_id),
            ("client_secret", client_secret),
        ])
        .send()
        .await?
        .json()
        .await
}

impl TdxClient {
    pub async fn new() -> Result<Self, Box<dyn Error>> {
        let client_id = std::env::var("TDX_CLIENT_ID")?;
        let client_secret = std::env::var("TDX_CLIENT_SECRET")?;
        let client = Client::new();

        let resp = fetch_token(&client, &client_id, &client_secret).await?;

        Ok(Self {
            token: RwLock::new(TokenState {
                access_token: resp.access_token,
                expires_at: Instant::now() + Duration::from_secs(resp.expires_in),
            }),
            client,
            client_id,
            client_secret,
        })
    }

    /// Returns a valid access token, refreshing it if fewer than 60 seconds remain.
    async fn ensure_token(&self) -> String {
        // Fast path: read lock only
        {
            let t = self.token.read().await;
            if t.expires_at > Instant::now() + Duration::from_secs(60) {
                return t.access_token.clone();
            }
        }

        // Slow path: acquire write lock and double-check before refreshing
        let mut t = self.token.write().await;
        if t.expires_at > Instant::now() + Duration::from_secs(60) {
            return t.access_token.clone();
        }

        match fetch_token(&self.client, &self.client_id, &self.client_secret).await {
            Ok(resp) => {
                t.access_token = resp.access_token.clone();
                t.expires_at = Instant::now() + Duration::from_secs(resp.expires_in);
                resp.access_token
            }
            Err(_) => t.access_token.clone(), // use stale token; upstream call will surface the error
        }
    }

    // ── A1: RealTimeByFrequency ──────────────────────────────────────────────

    pub async fn real_time_by_frequency(
        &self,
        city: &str,
        params: &QueryParams,
    ) -> Result<BusWrapper<A1Data>, reqwest::Error> {
        self.get(
            &format!("{BASE_URL}/v3/Bus/RealTimeByFrequency/City/{city}"),
            params,
        )
        .await
    }

    pub async fn real_time_by_frequency_route(
        &self,
        city: &str,
        route: &str,
        params: &QueryParams,
    ) -> Result<BusWrapper<A1Data>, reqwest::Error> {
        self.get(
            &format!("{BASE_URL}/v3/Bus/RealTimeByFrequency/City/{city}/{route}"),
            params,
        )
        .await
    }

    // ── A2: RealTimeNearStop ─────────────────────────────────────────────────

    pub async fn real_time_near_stop(
        &self,
        city: &str,
        params: &QueryParams,
    ) -> Result<BusWrapper<A2Data>, reqwest::Error> {
        self.get(
            &format!("{BASE_URL}/v3/Bus/RealTimeNearStop/City/{city}"),
            params,
        )
        .await
    }

    pub async fn real_time_near_stop_route(
        &self,
        city: &str,
        route: &str,
        params: &QueryParams,
    ) -> Result<BusWrapper<A2Data>, reqwest::Error> {
        self.get(
            &format!("{BASE_URL}/v3/Bus/RealTimeNearStop/City/{city}/{route}"),
            params,
        )
        .await
    }

    // ── N1: EstimatedTimeOfArrival ───────────────────────────────────────────

    pub async fn estimated_time_of_arrival(
        &self,
        city: &str,
        params: &QueryParams,
    ) -> Result<BusWrapper<N1Data>, reqwest::Error> {
        self.get(
            &format!("{BASE_URL}/v3/Bus/EstimatedTimeOfArrival/City/{city}"),
            params,
        )
        .await
    }

    pub async fn estimated_time_of_arrival_route(
        &self,
        city: &str,
        route: &str,
        params: &QueryParams,
    ) -> Result<BusWrapper<N1Data>, reqwest::Error> {
        self.get(
            &format!("{BASE_URL}/v3/Bus/EstimatedTimeOfArrival/City/{city}/{route}"),
            params,
        )
        .await
    }

    // ── S1: StopOfRoute ──────────────────────────────────────────────────────

    pub async fn stop_of_route(
        &self,
        city: &str,
        route: &str,
    ) -> Result<Vec<StopOfRouteEntry>, reqwest::Error> {
        let token = self.ensure_token().await;
        self.client
            .get(&format!("{BASE_URL}/v3/Bus/StopOfRoute/City/{city}/{route}"))
            .bearer_auth(&token)
            .query(&[("$format", "JSON")])
            .send()
            .await?
            .json()
            .await
    }

    // ── internal helper ──────────────────────────────────────────────────────

    async fn get<T: for<'de> Deserialize<'de>>(
        &self,
        url: &str,
        params: &QueryParams,
    ) -> Result<T, reqwest::Error> {
        let token = self.ensure_token().await;
        self.client
            .get(url)
            .bearer_auth(&token)
            .query(params)
            .send()
            .await?
            .json()
            .await
    }
}
