use axum::{extract::State, response::Html, routing::get, Json, Router};
use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use sysinfo::{Disks, MemoryRefreshKind, RefreshKind, System};
use tokio::process::Command;

const MAX_POINTS: usize = 120; // 10 minutes at 5s intervals

#[derive(Clone, Serialize)]
struct Sample {
    ts: u64,
    temp_c: f32,
    ram_used_mb: u64,
    ram_total_mb: u64,
    swap_used_mb: u64,
    swap_total_mb: u64,
}

#[derive(Clone, Serialize)]
struct DashboardPayload {
    history: Vec<Sample>,
    uptime_secs: u64,
    disk_used_gb: f64,
    disk_total_gb: f64,
    adguard_ok: bool,
    syncthing_ok: bool,
    caddy_ok: bool,
}

type SharedState = Arc<Mutex<DashboardPayload>>;

async fn read_soc_temp() -> f32 {
    tokio::fs::read_to_string("/sys/class/thermal/thermal_zone0/temp")
        .await
        .ok()
        .and_then(|s| s.trim().parse::<f32>().ok())
        .map(|milli| milli / 1000.0)
        .unwrap_or(0.0)
}

async fn read_uptime_secs() -> u64 {
    tokio::fs::read_to_string("/proc/uptime")
        .await
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .map(|secs| secs as u64)
        .unwrap_or(0)
}

async fn is_unit_active(unit: &str) -> bool {
    Command::new("systemctl")
        .args(["is-active", "--quiet", unit])
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

async fn collector(state: SharedState) {
    let mut sys = System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::everything()),
    );
    let mut disks = Disks::new_with_refreshed_list();
    let mut ring: VecDeque<Sample> = VecDeque::with_capacity(MAX_POINTS);

    loop {
        sys.refresh_memory();
        disks.refresh(true);

        let temp_c = read_soc_temp().await;
        let uptime_secs = read_uptime_secs().await;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        if ring.len() == MAX_POINTS {
            ring.pop_front();
        }
        ring.push_back(Sample {
            ts,
            temp_c,
            ram_used_mb: sys.used_memory() / 1_048_576,
            ram_total_mb: sys.total_memory() / 1_048_576,
            swap_used_mb: sys.used_swap() / 1_048_576,
            swap_total_mb: sys.total_swap() / 1_048_576,
        });

        let (disk_used_gb, disk_total_gb) = disks
            .iter()
            .find(|d| d.mount_point() == std::path::Path::new("/"))
            .map(|d| {
                let total = d.total_space() as f64 / 1_073_741_824.0;
                let avail = d.available_space() as f64 / 1_073_741_824.0;
                (total - avail, total)
            })
            .unwrap_or((0.0, 0.0));

        let adguard_ok = is_unit_active("AdGuardHome.service").await;
        let syncthing_ok = is_unit_active("syncthing@seanq.service").await;
        let caddy_ok = is_unit_active("caddy.service").await;

        {
            let mut lock = state.lock().unwrap();
            lock.history = ring.iter().cloned().collect();
            lock.uptime_secs = uptime_secs;
            lock.disk_used_gb = (disk_used_gb * 10.0).round() / 10.0;
            lock.disk_total_gb = (disk_total_gb * 10.0).round() / 10.0;
            lock.adguard_ok = adguard_ok;
            lock.syncthing_ok = syncthing_ok;
            lock.caddy_ok = caddy_ok;
        }

        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn index() -> Html<&'static str> {
    Html(include_str!("index.html"))
}

async fn metrics(State(state): State<SharedState>) -> Json<DashboardPayload> {
    let data = state.lock().unwrap().clone();
    Json(data)
}

#[tokio::main]
async fn main() {
    let state = Arc::new(Mutex::new(DashboardPayload {
        history: Vec::new(),
        uptime_secs: 0,
        disk_used_gb: 0.0,
        disk_total_gb: 0.0,
        adguard_ok: false,
        syncthing_ok: false,
        caddy_ok: false,
    }));

    tokio::spawn(collector(state.clone()));

    let app = Router::new()
        .route("/", get(index))
        .route("/api/metrics", get(metrics))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:9100")
        .await
        .expect("Failed to bind 127.0.0.1:9100");
    axum::serve(listener, app).await.unwrap();
}
