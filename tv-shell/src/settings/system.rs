//! What the settings ask of the host: programs (nmcli, wpctl, pw-dump,
//! systemctl, ip), sway's outputs and commands.

use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::process;
use crate::sway::Sway;

/// nmcli waits up to 45 s for a connection (`--wait 45`).
const LIMIT: Duration = Duration::from_secs(60);

pub trait System: Send + Sync {
    /// The program's stdout; an error (with its stderr) unless it exits with 0.
    fn run(&self, program: &str, args: &[&str]) -> Result<String, String>;
    /// sway's `get_outputs`.
    fn outputs(&self) -> Result<Value, String>;
    /// A sway command, an error unless sway reports success.
    fn sway(&self, command: &str) -> Result<(), String>;
}

pub struct Host {
    sway: Sway,
}

impl Host {
    pub fn from_env() -> Self {
        Self {
            sway: Sway::from_env(),
        }
    }
}

impl System for Host {
    fn run(&self, program: &str, args: &[&str]) -> Result<String, String> {
        // Checked up front: under qemu-user spawning a missing program
        // "succeeds" and only exits 127 later.
        if !process::found(program) {
            return Err(format!("{program}: not found"));
        }
        let mut command = Command::new(program);
        command.args(args).env("LC_ALL", "C");
        process::succeed(&mut command, LIMIT)
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn outputs(&self) -> Result<Value, String> {
        self.sway.outputs()
    }

    fn sway(&self, command: &str) -> Result<(), String> {
        self.sway.command(command)
    }
}
