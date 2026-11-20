//! EasyTier network process lifecycle: spawn, monitor virtual IP, stop.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eyre::WrapErr;
use futures::StreamExt;
use serde::Serialize;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio_util::codec::{FramedRead, LinesCodec};

use super::binary::{binary_path, validate_node};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EasyTierStatus {
    Idle,
    Starting,
    Running,
    Error,
}

impl EasyTierStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct EasyTierState {
    pub status: EasyTierStatus,
    /// IPv4 assigned by EasyTier (e.g. 10.126.126.5), once detected.
    pub virtual_ip: Option<String>,
    pub network_name: Option<String>,
    pub error: Option<String>,
    pub recent_output: Vec<String>,
}

impl Default for EasyTierState {
    fn default() -> Self {
        Self {
            status: EasyTierStatus::Idle,
            virtual_ip: None,
            network_name: None,
            error: None,
            recent_output: Vec::new(),
        }
    }
}

struct EasyTierProcess {
    child: Child,
    _stop: Arc<AtomicBool>,
}

impl Drop for EasyTierProcess {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

static STATE: std::sync::LazyLock<Arc<Mutex<EasyTierState>>> =
    std::sync::LazyLock::new(|| Arc::new(Mutex::new(EasyTierState::default())));
static PROCESS: std::sync::LazyLock<Mutex<Option<EasyTierProcess>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));
static STOP: std::sync::LazyLock<Arc<AtomicBool>> =
    std::sync::LazyLock::new(|| Arc::new(AtomicBool::new(false)));
const MAX_OUTPUT_LINES: usize = 200;

pub async fn get_state() -> EasyTierState {
    STATE.lock().await.clone()
}

/// Parses an assigned IPv4 from an EasyTier stdout line. EasyTier logs the
/// virtual IP in several formats; accept `10.126.126.x` anywhere in the line.
pub(crate) fn parse_virtual_ip(line: &str) -> Option<String> {
    // Strip ANSI escapes crudely for matching.
    let clean = strip_ansi(line);
    let bytes = clean.as_bytes();
    let mut index = 0;
    while index + 11 <= bytes.len() {
        if bytes[index..index + 4] == *b"10.1"
            || bytes[index..index + 4] == *b"10."
        {
            // Scan a candidate IPv4 token.
            let start = index;
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_digit() || bytes[end] == b'.')
            {
                end += 1;
            }
            let token = &clean[start..end];
            let octets: Vec<&str> = token.split('.').collect();
            if octets.len() == 4
                && octets
                    .iter()
                    .all(|part| !part.is_empty() && part.parse::<u8>().is_ok())
            {
                return Some(token.to_string());
            }
            index = end.max(start + 1);
        } else {
            index += 1;
        }
    }
    None
}

fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            while let Some(&next) = chars.peek() {
                chars.next();
                if next == 'm' {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn hidden_command(path: &std::path::Path) -> Command {
    let mut command = Command::new(path);
    command
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null());
    #[cfg(target_os = "windows")]
    command.creation_flags(0x0800_0000);
    command
}

/// Starts an EasyTier network. `nodes` is a list of peer URIs. The network
/// name and secret isolate the virtual LAN.
pub async fn start_network(
    network_name: String,
    network_secret: String,
    nodes: Vec<String>,
) -> eyre::Result<()> {
    for node in &nodes {
        validate_node(node)?;
    }
    if nodes.is_empty() {
        eyre::bail!("at least one EasyTier node is required");
    }

    stop_network().await;

    let binary = binary_path();
    if !binary.is_file() {
        eyre::bail!("EasyTier binary is not installed");
    }

    {
        let mut state = STATE.lock().await;
        state.status = EasyTierStatus::Starting;
        state.virtual_ip = None;
        state.network_name = Some(network_name.clone());
        state.error = None;
    }

    let peers = nodes.join(",");
    let mut command = hidden_command(&binary);
    command
        .arg("--network-name")
        .arg(&network_name)
        .arg("--network-secret")
        .arg(&network_secret)
        .arg("--peers")
        .arg(peers)
        .arg("--dhcp")
        .arg("true")
        .env("NO_COLOR", "1")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = command.spawn().wrap_err("spawn easytier-core")?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| eyre::eyre!("no stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| eyre::eyre!("no stderr"))?;

    let stop = STOP.clone();
    stop.store(false, Ordering::Relaxed);
    let state_for_task = STATE.clone();
    let stop_task = stop.clone();

    tokio::spawn(async move {
        let lines =
            FramedRead::new(stdout, LinesCodec::new_with_max_length(64 * 1024));
        monitor_lines(lines, state_for_task, stop_task).await;
    });
    let state_for_err = STATE.clone();
    tokio::spawn(async move {
        let lines =
            FramedRead::new(stderr, LinesCodec::new_with_max_length(64 * 1024));
        monitor_lines(lines, state_for_err, stop).await;
    });

    *PROCESS.lock().await = Some(EasyTierProcess {
        child,
        _stop: STOP.clone(),
    });
    Ok(())
}

async fn monitor_lines(
    mut lines: FramedRead<impl tokio::io::AsyncRead + Unpin, LinesCodec>,
    state: Arc<Mutex<EasyTierState>>,
    stop: Arc<AtomicBool>,
) {
    while let Some(Ok(line)) = lines.next().await {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let mut guard = state.lock().await;
        if guard.recent_output.len() >= MAX_OUTPUT_LINES {
            guard.recent_output.remove(0);
        }
        guard.recent_output.push(line.clone());
        if guard.virtual_ip.is_none()
            && let Some(ip) = parse_virtual_ip(&line)
        {
            guard.virtual_ip = Some(ip);
            guard.status = EasyTierStatus::Running;
        }
    }
}

pub async fn stop_network() {
    STOP.store(true, Ordering::Relaxed);
    if let Some(mut process) = PROCESS.lock().await.take() {
        let _ = process.child.start_kill();
    }
    let mut state = STATE.lock().await;
    state.status = EasyTierStatus::Idle;
    state.virtual_ip = None;
    state.network_name = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_virtual_ip_from_easytier_log() {
        assert_eq!(
            parse_virtual_ip("INFO easytier::core] Virtual IP: 10.126.126.5"),
            Some("10.126.126.5".to_string())
        );
        assert_eq!(
            parse_virtual_ip(
                "[\u{1b}[32mINFO\u{1b}[0m] ipv4: 10.126.126.42/24"
            ),
            Some("10.126.126.42".to_string())
        );
    }

    #[test]
    fn ignores_lines_without_virtual_ip() {
        assert_eq!(parse_virtual_ip("starting easytier"), None);
        assert_eq!(parse_virtual_ip("peer 192.168.1.10 connected"), None);
    }

    #[test]
    fn strips_ansi_escapes() {
        assert_eq!(strip_ansi("\u{1b}[31mred\u{1b}[0m"), "red");
    }
}
