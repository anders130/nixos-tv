//! About this TV: name, addresses, the NixOS version and generation, uptime,
//! free storage and memory; Restart and Shut down open the power menu.

use serde_json::Value;

use super::{Action, Page, Row, Section, Settings, Status};

pub fn bytes(n: u64) -> String {
    const GB: f64 = 1_000_000_000.0;
    #[allow(clippy::cast_precision_loss)]
    let gb = n as f64 / GB;
    if gb >= 10.0 {
        format!("{gb:.0} GB")
    } else if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{} MB", n / 1_000_000)
    }
}

pub fn uptime(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86400, seconds % 86400 / 3600, seconds % 3600 / 60);
    match (days, hours) {
        (0, 0) => format!("{minutes} min"),
        (0, h) => format!("{h} h {minutes} min"),
        (d, h) => format!("{d} d {h} h"),
    }
}

/// `MemAvailable` and `MemTotal` from `/proc/meminfo`, in bytes.
pub fn memory(meminfo: &str) -> Option<(u64, u64)> {
    let field = |name: &str| {
        meminfo
            .lines()
            .find(|l| l.starts_with(name))?
            .split_whitespace()
            .nth(1)?
            .parse::<u64>()
            .ok()
            .map(|kb| kb * 1024)
    };
    Some((field("MemAvailable:")?, field("MemTotal:")?))
}

/// The generation from the system profile's link (`system-42-link`).
pub fn generation(link: &str) -> Option<u64> {
    link.rsplit('/')
        .next()?
        .strip_prefix("system-")?
        .strip_suffix("-link")?
        .parse()
        .ok()
}

/// `ip -j -4 addr show scope global`: `wlan0 192.168.1.20`.
pub fn addresses(json: &Value) -> Vec<String> {
    json.as_array()
        .into_iter()
        .flatten()
        .flat_map(|link| {
            let name = link
                .get("ifname")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_owned();
            link.get("addr_info")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(move |a| Some(format!("{} ({name})", a.get("local")?.as_str()?)))
        })
        .collect()
}

/// Free and total bytes of the file system holding `path`.
fn storage(path: &str) -> Option<(u64, u64)> {
    let path = std::ffi::CString::new(path).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: a valid C string and a zeroed statvfs to fill in.
    if unsafe { libc::statvfs(path.as_ptr(), &raw mut stat) } != 0 {
        return None;
    }
    #[allow(clippy::useless_conversion)]
    let block = u64::from(stat.f_frsize);
    #[allow(clippy::useless_conversion)]
    Some((
        u64::from(stat.f_bavail) * block,
        u64::from(stat.f_blocks) * block,
    ))
}

fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_owned())
}

pub fn page(settings: &Settings) -> Page {
    let mut rows = Vec::new();
    let mut info = |id: &str, label: &str, value: Option<String>| {
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            rows.push(Row::info(id, label, value));
        }
    };
    let name = read("/proc/sys/kernel/hostname").unwrap_or_default();
    info("name", "Name", Some(name.clone()));
    let all = settings
        .inner
        .system
        .run("ip", &["-j", "-4", "addr", "show", "scope", "global"])
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map(|json| addresses(&json))
        .unwrap_or_default();
    let first = all
        .first()
        .map(|a| a.split(' ').next().unwrap_or(a).to_owned())
        .unwrap_or_else(|| "Offline".into());
    let status =
        Status::new("THIS TV", name.clone(), first.clone()).summary(format!("{name} · {first}"));
    info(
        "address",
        "Address",
        Some(if all.is_empty() {
            "Offline".into()
        } else {
            all.join(", ")
        }),
    );
    let version = settings
        .inner
        .system
        .run("/run/current-system/sw/bin/nixos-version", &["--json"])
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let field = |key: &str| version.as_ref()?.get(key)?.as_str().map(str::to_owned);
    info(
        "nixos",
        "NixOS",
        field("nixosVersion").or_else(|| read("/run/current-system/nixos-version")),
    );
    info(
        "generation",
        "Generation",
        std::fs::read_link("/nix/var/nix/profiles/system")
            .ok()
            .and_then(|l| generation(&l.to_string_lossy()))
            .map(|g| g.to_string()),
    );
    info(
        "revision",
        "Configuration",
        field("configurationRevision").map(|r| r.chars().take(12).collect()),
    );
    info(
        "uptime",
        "Up for",
        read("/proc/uptime")
            .and_then(|u| u.split('.').next()?.parse::<u64>().ok())
            .map(uptime),
    );
    info(
        "storage",
        "Storage",
        storage("/").map(|(free, total)| format!("{} free of {}", bytes(free), bytes(total))),
    );
    info(
        "memory",
        "Memory",
        read("/proc/meminfo")
            .and_then(|m| memory(&m))
            .map(|(free, total)| format!("{} free of {}", bytes(free), bytes(total))),
    );
    for (id, label) in [("restart", "Restart"), ("shutdown", "Shut down")] {
        rows.push(
            Row::button(
                id,
                format!("{label}…"),
                "",
                Action {
                    shell: Some(format!("power:{id}")),
                    ..Action::new(id, label, Value::Null)
                },
            )
            .icon("power"),
        );
    }
    Page {
        section: Section::About,
        status,
        rows,
        hint: String::new(),
        prompt: None,
        notice: None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::fake::fixture;
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(bytes(12_345_678_901), "12 GB");
        assert_eq!(bytes(1_234_567_890), "1.2 GB");
        assert_eq!(bytes(345_000_000), "345 MB");
        assert_eq!(uptime(59 * 60), "59 min");
        assert_eq!(uptime(3 * 3600 + 120), "3 h 2 min");
        assert_eq!(uptime(2 * 86400 + 5 * 3600), "2 d 5 h");
        assert_eq!(
            memory("MemTotal: 4000 kB\nMemFree: 1 kB\nMemAvailable: 1000 kB\n"),
            Some((1_024_000, 4_096_000))
        );
        assert_eq!(generation("/nix/var/nix/profiles/system-42-link"), Some(42));
        assert_eq!(generation("system-42-link"), Some(42));
        let ip = json!([{"ifname": "wlan0", "addr_info": [{"local": "192.168.1.20"}]}]);
        assert_eq!(addresses(&ip), ["192.168.1.20 (wlan0)"]);
    }

    #[test]
    fn the_page_ends_with_the_power_shortcuts() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        fake.answer("/run/current-system/sw/bin/nixos-version --json", r#"{"nixosVersion": "26.11.20261201.abcdef0", "configurationRevision": "0123456789abcdef"}"#);
        let page = settings.page(Section::About, None);
        let nixos = page.rows.iter().find(|r| r.id == "nixos").unwrap();
        assert_eq!(nixos.value, "26.11.20261201.abcdef0");
        let revision = page.rows.iter().find(|r| r.id == "revision").unwrap();
        assert_eq!(revision.value, "0123456789ab");
        let last = page.rows.last().unwrap();
        assert_eq!(last.actions[0].shell.as_deref(), Some("power:shutdown"));
        assert!(page.rows.iter().any(|r| r.id == "storage"));
    }
}
