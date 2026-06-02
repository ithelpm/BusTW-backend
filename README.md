# BusTW Backend

一個以 [Axum](https://github.com/tokio-rs/axum) 建構的輕量代理伺服器，封裝 [TDX（交通資料服務平台）](https://tdx.transportdata.tw) API，提供簡化的公車即時到站資料，並內建快取機制以減少對上游的請求次數。

## 功能特色

- **即時公車資料** — 查詢 TDX `RealTimeNearStop`（A2），回傳每台公車目前接近哪個站牌
- **自動更新 Token** — OAuth2 client credentials Token 在過期前自動刷新，長時間運行不需重啟
- **回應快取** — 以 TDX 回傳的 `update_interval` 作為 TTL，避免重複打上游 API
- **精簡回應格式** — 去除 GPS 座標與內部 ID，只回傳 UI 實際需要的欄位

## 環境需求

- Rust（edition 2024）
- TDX API 帳號 — 請至 [tdx.transportdata.tw](https://tdx.transportdata.tw) 申請

## 安裝與設定

```bash
# 1. Clone 專案
git clone https://github.com/ithelpm/BusTW-backend.git
cd BusTW-backend

# 2. 複製環境變數範本並填入憑證
cp .example.env .env
```

編輯 `.env`：

```env
TDX_CLIENT_ID=your_client_id
TDX_CLIENT_SECRET=your_client_secret
```

## 啟動

```bash
cargo run
```

伺服器預設監聽 `http://0.0.0.0:3000`。

## API

### `GET /api/ping`

健康檢查。

**回應：** `pong`

---

### `GET /routes?city={城市}&route={路線}`

回傳指定路線上所有行駛中公車的目前位置（接近哪個站牌）。

**查詢參數：**

| 參數 | 必填 | 說明 |
|---|---|---|
| `city` | ✓ | 城市名稱（例如：`Tainan`） |
| `route` | ✓ | 路線名稱或編號（例如：`1`、`88`） |

**範例：**

```bash
curl "http://localhost:3000/routes?city=Tainan&route=1"
```

**回應格式：**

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

**`direction` 說明：** `0` = 去程，`1` = 返程

**`bus_status` 說明：** `0` = 正常行駛，`1` = 未服務，`2` = 故障，`3` = 已結束服務

**錯誤回應：**

| 狀態碼 | 原因 |
|---|---|
| `422` | 缺少 `city` 或 `route` 參數 |
| `502` | TDX 上游請求失敗 |

## 環境變數

| 變數名稱 | 說明 |
|---|---|
| `TDX_CLIENT_ID` | TDX API 用戶端 ID |
| `TDX_CLIENT_SECRET` | TDX API 用戶端金鑰 |

## 專案結構

```
src/
├── main.rs          # 伺服器進入點、AppState 初始化
├── handler.rs       # GET /routes 處理器、快取邏輯、回應 DTO
└── request/
    ├── mod.rs
    └── api.rs       # TdxClient — OAuth2 Token 管理、TDX API 方法
```
