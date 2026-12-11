//! HTTP for the network sources, through curl (TLS without a Rust TLS
//! stack; the unit puts curl on PATH). HTTPS only (also after redirects, at
//! most 5), retried twice when busy (429, 503: curl waits as `Retry-After`
//! says), bounded in time and size; the URL is passed with `--url`, so a
//! source-provided location can never become a curl option.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::process;

const API_LIMIT: Duration = Duration::from_secs(30);
const DOWNLOAD_LIMIT: Duration = Duration::from_secs(120);
const MAX_BYTES: u64 = 64 * 1024 * 1024;

pub trait Http: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, String>;
    fn download(&self, url: &str, to: &Path) -> Result<(), String>;
}

pub struct Curl {
    pub user_agent: String,
}

impl Curl {
    fn command(&self, url: &str, limit: Duration) -> Command {
        let mut command = Command::new("curl");
        command
            .args([
                "--silent",
                "--show-error",
                "--fail",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-redirs",
                "5",
                "--retry",
                "2",
                "--max-time",
            ])
            .arg(limit.as_secs().to_string())
            .arg("--max-filesize")
            .arg(MAX_BYTES.to_string())
            .arg("--user-agent")
            .arg(&self.user_agent)
            .arg("--url")
            .arg(url);
        command
    }
}

impl Http for Curl {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let limit = API_LIMIT + Duration::from_secs(5);
        Ok(process::succeed(&mut self.command(url, API_LIMIT), limit)?.stdout)
    }

    fn download(&self, url: &str, to: &Path) -> Result<(), String> {
        let limit = DOWNLOAD_LIMIT + Duration::from_secs(5);
        process::succeed(
            self.command(url, DOWNLOAD_LIMIT).arg("--output").arg(to),
            limit,
        )
        .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_https_only_and_never_options() {
        let curl = Curl {
            user_agent: "ua".into(),
        };
        let command = curl.command("-o/etc/passwd", Duration::from_secs(1));
        let args: Vec<&str> = command.get_args().filter_map(|a| a.to_str()).collect();
        let url = args.iter().position(|a| *a == "--url").unwrap();
        assert_eq!(args[url + 1], "-o/etc/passwd");
        assert_eq!(url + 2, args.len(), "the URL is last");
        for pair in [
            ["--proto", "=https"],
            ["--proto-redir", "=https"],
            ["--max-redirs", "5"],
        ] {
            assert!(args.windows(2).any(|w| w == pair), "{pair:?} in {args:?}");
        }
    }
}
