use axum::{extract::State, response::Html, routing::get, Json, Router};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    env, fs,
    os::unix::fs::MetadataExt,
    path::Path,
    sync::{Arc, Mutex, RwLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use sysinfo::{Disks, MemoryRefreshKind, RefreshKind, System};
use tokio::{
    process::Command,
    signal::unix::{signal, SignalKind},
    sync::Notify,
};

const MAX_POINTS: usize = 120;

#[derive(Clone, Deserialize)]
struct ServiceConfig {
    name: String,
    unit: String,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    url: Option<String>,
}

#[derive(Clone, Default, Deserialize)]
struct FilesystemsConfig {
    #[serde(default = "default_fs_paths")]
    paths: Vec<String>,
}

fn default_fs_paths() -> Vec<String> {
    vec!["/".to_string()]
}

#[derive(Clone, Deserialize)]
struct AppConfig {
    #[serde(default = "default_bind")]
    bind_addr: String,
    #[serde(default = "default_poll")]
    poll_interval_secs: u64,
    #[serde(default)]
    services: Vec<ServiceConfig>,
    #[serde(default)]
    filesystems: FilesystemsConfig,
}

fn default_bind() -> String {
    "127.0.0.1:9100".to_string()
}

fn default_poll() -> u64 {
    5
}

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
struct ServiceStatus {
    name: String,
    active: bool,
    url: Option<String>,
}

#[derive(Clone, Serialize)]
struct FilesystemStatus {
    path: String,
    mount_point: String,
    used_gb: f64,
    total_gb: f64,
}

#[derive(Clone, Serialize)]
struct DashboardPayload {
    app_name: &'static str,
    version: &'static str,
    hostname: String,
    history: Vec<Sample>,
    uptime_secs: u64,
    filesystems: Vec<FilesystemStatus>,
    services: Vec<ServiceStatus>,
}

type SharedState = Arc<Mutex<DashboardPayload>>;
type SharedConfig = Arc<RwLock<AppConfig>>;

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

async fn is_unit_active(unit: &str, user: Option<&str>) -> bool {
    let mut cmd = Command::new("systemctl");
    if let Some(u) = user {
        // Requires root privileges to bridge across the system bus into a user's systemd instance
        let machine = format!("{}@.host", u);
        cmd.args(["--machine", &machine, "--user"]);
    }
    cmd.args(["is-active", "--quiet", unit])
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

fn resolve_filesystem(disks: &Disks, target_path: &str) -> FilesystemStatus {
    let target = Path::new(target_path);
    let target_dev = fs::metadata(target).ok().map(|m| m.dev());

    // 1. Match by Unix device ID (st_dev) so subdirectories resolve to their host mount
    let matched_disk = target_dev
        .and_then(|dev| {
            disks.iter().find(|d| {
                fs::metadata(d.mount_point())
                    .map(|m| m.dev() == dev)
                    .unwrap_or(false)
            })
        })
        // 2. Fallback: longest mount-point prefix match
        .or_else(|| {
            disks
                .iter()
                .filter(|d| target.starts_with(d.mount_point()))
                .max_by_key(|d| d.mount_point().as_os_str().len())
        });

    if let Some(d) = matched_disk {
        let total = d.total_space() as f64 / 1_073_741_824.0;
        let avail = d.available_space() as f64 / 1_073_741_824.0;
        let used = (total - avail).max(0.0);
        FilesystemStatus {
            path: target_path.to_string(),
            mount_point: d.mount_point().to_string_lossy().into_owned(),
            used_gb: (used * 10.0).round() / 10.0,
            total_gb: (total * 10.0).round() / 10.0,
        }
    } else {
        FilesystemStatus {
            path: target_path.to_string(),
            mount_point: "unmounted".to_string(),
            used_gb: 0.0,
            total_gb: 0.0,
        }
    }
}

async fn collector(state: SharedState, cfg: SharedConfig, reload_notify: Arc<Notify>) {
    let mut sys = System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::everything()),
    );
    let mut disks = Disks::new_with_refreshed_list();
    let mut ring: VecDeque<Sample> = VecDeque::with_capacity(MAX_POINTS);

    loop {
        let current_cfg = cfg.read().unwrap().clone();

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

        let filesystems: Vec<FilesystemStatus> = current_cfg
            .filesystems
            .paths
            .iter()
            .map(|p| resolve_filesystem(&disks, p))
            .collect();

        let mut statuses = Vec::with_capacity(current_cfg.services.len());
        for svc in &current_cfg.services {
            let active = is_unit_active(&svc.unit, svc.user.as_deref()).await;
            statuses.push(ServiceStatus {
                name: svc.name.clone(),
                active,
                url: svc.url.clone(),
            });
        }

        {
            let mut lock = state.lock().unwrap();
            lock.history = ring.iter().cloned().collect();
            lock.uptime_secs = uptime_secs;
            lock.filesystems = filesystems;
            lock.services = statuses;
        }

        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(current_cfg.poll_interval_secs)) => {}
            _ = reload_notify.notified() => {}
        }
    }
}

async fn watch_sighup(config_path: String, cfg: SharedConfig, reload_notify: Arc<Notify>) {
    let mut hup = signal(SignalKind::hangup()).expect("Failed to register SIGHUP handler");
    while hup.recv().await.is_some() {
        match parse_config(&config_path) {
            Ok(new_cfg) => {
                *cfg.write().unwrap() = new_cfg;
                reload_notify.notify_one();
                eprintln!("Reloaded configuration from {}", config_path);
            }
            Err(err) => {
                eprintln!("Config reload failed (keeping active config): {}", err);
            }
        }
    }
}

async fn index() -> Html<&'static str> {
    Html(include_str!("index.html"))
}

async fn metrics(State(state): State<SharedState>) -> Json<DashboardPayload> {
    let data = state.lock().unwrap().clone();
    Json(data)
}

fn config_path_from_args() -> String {
    let args: Vec<String> = env::args().collect();
    args.windows(2)
        .find(|w| w[0] == "--config" || w[0] == "-c")
        .map(|w| w[1].clone())
        .unwrap_or_else(|| "/etc/minimonitor/config.yaml".to_string())
}

fn parse_config(path: &str) -> Result<AppConfig, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read error: {}", e))?;
    yaml_serde::from_str(&raw).map_err(|e| format!("YAML parse error: {}", e))
}

#[tokio::main]
async fn main() {
    let config_path = config_path_from_args();
    let initial_cfg = parse_config(&config_path)
        .unwrap_or_else(|e| panic!("Failed to load '{}': {}", config_path, e));
    let bind_addr = initial_cfg.bind_addr.clone();
    let hostname = System::host_name().unwrap_or_else(|| "unknown-host".to_string());

    let shared_cfg = Arc::new(RwLock::new(initial_cfg));
    let reload_notify = Arc::new(Notify::new());

    let state = Arc::new(Mutex::new(DashboardPayload {
        app_name: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        hostname,
        history: Vec::new(),
        uptime_secs: 0,
        filesystems: Vec::new(),
        services: Vec::new(),
    }));

    tokio::spawn(watch_sighup(
        config_path,
        shared_cfg.clone(),
        reload_notify.clone(),
    ));
    tokio::spawn(collector(state.clone(), shared_cfg, reload_notify));

    let app = Router::new()
        .route("/", get(index))
        .route("/api/metrics", get(metrics))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .unwrap_or_else(|e| panic!("Failed to bind {}: {}", bind_addr, e));
    axum::serve(listener, app).await.unwrap();
}
