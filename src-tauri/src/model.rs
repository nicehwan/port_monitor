use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fmt,
    time::{SystemTime, UNIX_EPOCH},
};

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppError {
    pub code: String,
    pub message: String,
}
impl AppError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}
impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}
impl std::error::Error for AppError {}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessIdentity {
    pub pid: u32,
    pub started_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessInfo {
    pub identity: ProcessIdentity,
    pub name: String,
    pub executable_path: String,
    pub owner_id: String,
    pub is_current_user: bool,
    pub parent_pid: u32,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SocketRow {
    pub pid: Option<u32>,
    pub protocol: String,
    pub family: String,
    pub local_address: String,
    pub local_port: u16,
}
impl SocketRow {
    pub fn key(&self) -> String {
        format!(
            "{}:{}:{}:{}:{}",
            self.protocol,
            self.family,
            self.local_address,
            self.local_port,
            self.pid
                .map(|p| p.to_string())
                .unwrap_or_else(|| "unknown".into())
        )
    }
    pub fn scope(&self) -> &'static str {
        match self
            .local_address
            .split('%')
            .next()
            .unwrap_or_default()
            .parse::<std::net::IpAddr>()
        {
            Ok(ip) if ip.is_loopback() => "loopback",
            Ok(ip) if ip.is_unspecified() => "wildcard",
            Ok(std::net::IpAddr::V6(ip))
                if ip.to_ipv4_mapped().is_some_and(|v| v.is_loopback()) =>
            {
                "loopback"
            }
            Ok(_) => "specific",
            Err(_) => "unknown",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Description {
    pub text: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortEntry {
    pub key: String,
    #[serde(flatten)]
    pub socket: SocketRow,
    pub scope: String,
    pub state: String,
    pub process: Option<ProcessInfo>,
    pub descriptions: Vec<Description>,
    pub termination: String,
    pub note_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub id: String,
    pub observed_at: u64,
    pub platform: String,
    pub elevated: bool,
    pub warnings: Vec<String>,
    pub entries: Vec<PortEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TerminationMode {
    Graceful,
    Force,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminationRequest {
    pub target: ProcessInfo,
    pub anchor: SocketRow,
    pub requester: ProcessIdentity,
    pub mode: TerminationMode,
    pub issued_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminationPlan {
    pub token: String,
    pub expires_at: u64,
    pub process: ProcessInfo,
    pub mode: TerminationMode,
    pub affected: Vec<SocketRow>,
    pub requires_admin: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminationOutcome {
    pub status: String,
    pub message: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub at: u64,
    pub pid: u32,
    pub process_name: String,
    pub mode: TerminationMode,
    pub elevated: bool,
    pub status: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub version: u32,
    pub refresh_ms: u64,
    pub theme: String,
    pub notes: BTreeMap<String, String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            refresh_ms: 2000,
            theme: "system".into(),
            notes: BTreeMap::new(),
        }
    }
}
impl Settings {
    pub fn validate(&self) -> AppResult<()> {
        if self.version != 1
            || ![1000, 2000, 5000, 10000].contains(&self.refresh_ms)
            || !["system", "light", "dark"].contains(&self.theme.as_str())
            || self.notes.len() > 500
            || self
                .notes
                .iter()
                .any(|(k, v)| k.len() > 500 || v.chars().count() > 500)
        {
            return Err(AppError::new(
                "invalid_settings",
                "설정 값 또는 메모 길이가 올바르지 않습니다.",
            ));
        }
        Ok(())
    }
}
