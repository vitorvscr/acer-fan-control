pub mod control;
pub mod hardware;
pub mod secureboot;
pub mod stats;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub const SOCKET: &str = "/run/acer-fan-control.sock";
pub const MANUAL_MARKER: &str = "/run/acer-fan-control/manual";
pub const CPU_MIN_PERCENT: u8 = 65;
pub const GPU_MIN_PERCENT: u8 = 35;
pub const MODEL: &str = "Nitro AN515-44";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Status {
    pub cpu_temp: Option<u32>,
    pub gpu_temp: Option<u32>,
    pub cpu_rpm: Option<u32>,
    pub gpu_rpm: Option<u32>,
    pub coolboost: Option<bool>,
    pub mode: String,
    #[serde(default)]
    pub manual: [Option<u8>; 2],
    pub remaining: u64,
    pub notice: String,
}

#[derive(Serialize, Deserialize)]
pub struct Reply {
    pub status: Option<Status>,
    pub error: Option<String>,
}

pub fn request(action: &str) -> Result<Option<Status>> {
    let mut stream = UnixStream::connect(SOCKET).context("Serviço das ventoinhas indisponível")?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    writeln!(stream, "{action}")?;
    let mut response = String::new();
    BufReader::new(stream).read_line(&mut response)?;
    let reply: Reply = serde_json::from_str(&response)?;
    if let Some(error) = reply.error {
        anyhow::bail!(error);
    }
    Ok(reply.status)
}
