# BusTW Backend

A lightweight Axum proxy server that wraps the [TDX (Transport Data eXchange)](https://tdx.transportdata.tw) API to expose simplified real-time bus near-stop data with built-in caching.

## Features

- **Real-time bus data** — queries TDX `RealTimeNearStop` (A2) to show which stop each bus is currently near
- **Automatic token refresh** — OAuth2 client-credentials token is refreshed before expiry; no restarts needed for long-running deployments
- **Response caching** — uses TDX's own `update_interval` as TTL to avoid redundant upstream calls
- **Minimal response** — strips GPS coordinates and internal IDs; returns only what a UI needs

## Requirements

- Rust (edition 2024)
- TDX API credentials — register at [tdx.transportdata.tw](https://tdx.transportdata.tw)

## Setup

```bash
# 1. Clone the repo
git clone https://github.com/ithelpm/BusTW-backend.git
cd BusTW-backend

# 2. Copy the environment template and fill in your credentials
cp .example.env .env
```

Edit `.env`:
```env
TDX_CLIENT_ID=your_client_id
TDX_CLIENT_SECRET=your_client_secret
```

## Running

```bash
cargo run
```

The server starts on `http://0.0.0.0:3000`.

## API

### `GET /api/ping`

Health check.

**Response:** `pong`

---

### `GET /routes?city={city}&route={routeName}`

Returns all buses currently on a given route and which stop each is near.

**Query parameters:**

| Parameter | Required | Description |
|---|---|---|
| `city` | ✓ | City name (e.g. `Tainan`) |
| `route` | ✓ | Route name or number (e.g. `1`, `88`) |

**Example:**

```bash
curl "http://localhost:3000/routes?city=Tainan&route=1"
```

**Response:**

```json
{
  "city": "Tainan",
  "route": "1",
  "update_time": "2026-06-02T10:00:00+08:00",
  "ttl_seconds": 30,
  "buses": [
    {
      "plate_numb": "ABC-1234",
      "direction": 0,
      "stop_name_zh": "台南火車站",
      "stop_name_en": "Tainan Station",
      "stop_sequence": 5,
      "bus_status": 0
    }
  ]
}
```

**`direction`** — `0` = outbound, `1` = inbound

**`bus_status`** — `0` = normal, `1` = not in service, `2` = breakdown, `3` = end of service

**Error responses:**

| Status | Condition |
|---|---|
| `422` | Missing `city` or `route` parameter |
| `502` | TDX upstream request failed |

## Environment Variables

| Variable | Description |
|---|---|
| `TDX_CLIENT_ID` | TDX API client ID |
| `TDX_CLIENT_SECRET` | TDX API client secret |

## Project Structure

```
src/
├── main.rs          # Server entry point, AppState initialisation
├── handler.rs       # GET /routes handler, caching, response DTOs
└── request/
    ├── mod.rs
    └── api.rs       # TdxClient — OAuth2 token management, TDX API methods
```
