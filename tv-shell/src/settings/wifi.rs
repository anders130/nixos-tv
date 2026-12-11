//! Wi-Fi through nmcli: the network in use and its signal, the networks in
//! range, connecting (a password goes to NetworkManager in a file of the
//! user's runtime directory, readable by the user only and removed right
//! after, never on a command line or in a log) and forgetting. Profiles
//! from the NixOS configuration (`networking.networkmanager.ensureProfiles`)
//! cannot be forgotten: they would come back with the next boot or switch.

use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

use super::{Action, Page, Row, Section, Settings, Status};
use crate::prefs::Defaults;
use crate::protocol::Secret;

const WIFI: &str = "802-11-wireless";
/// Seconds nmcli waits for a connection to come up.
const WAIT: &str = "45";

/// nmcli's terse output: `:` separates, `\` escapes.
pub fn split(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    fields.last_mut().unwrap().push(next);
                }
            }
            ':' => fields.push(String::new()),
            c => fields.last_mut().unwrap().push(c),
        }
    }
    fields
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    pub ssid: String,
    pub signal: u8,
    pub security: String,
    pub active: bool,
}

impl Network {
    pub fn secure(&self) -> bool {
        !self.security.is_empty() && self.security != "--"
    }

    /// WPA3-only networks want SAE, everything else with a key WPA-PSK.
    pub fn key_mgmt(&self) -> &'static str {
        if self.security.contains("WPA3")
            && !self.security.contains("WPA2")
            && !self.security.contains("WPA1")
        {
            "sae"
        } else {
            "wpa-psk"
        }
    }
}

/// `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY device wifi list`: one entry
/// per network name (the strongest access point), hidden ones left out,
/// the one in use first, then by signal.
pub fn networks(list: &str) -> Vec<Network> {
    let mut by_name: BTreeMap<String, Network> = BTreeMap::new();
    for line in list.lines() {
        let fields = split(line);
        let [in_use, ssid, signal, security] = fields.as_slice() else {
            continue;
        };
        if ssid.is_empty() || ssid == "--" {
            continue;
        }
        let network = Network {
            ssid: ssid.clone(),
            signal: signal.trim().parse().unwrap_or(0),
            security: security.trim().to_owned(),
            active: in_use.trim() == "*",
        };
        by_name
            .entry(ssid.clone())
            .and_modify(|seen| {
                seen.active |= network.active;
                if network.signal > seen.signal {
                    seen.signal = network.signal;
                    seen.security.clone_from(&network.security);
                }
            })
            .or_insert(network);
    }
    let mut all: Vec<Network> = by_name.into_values().collect();
    all.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then(b.signal.cmp(&a.signal))
            .then(a.ssid.cmp(&b.ssid))
    });
    all
}

/// A saved Wi-Fi connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub uuid: String,
    pub ssid: String,
    pub active: bool,
}

/// `nmcli -t -f NAME,UUID,TYPE,ACTIVE connection show`: the Wi-Fi ones
/// (name, uuid, active), their SSID still to be filled in.
pub fn connections(list: &str) -> Vec<Profile> {
    list.lines()
        .filter_map(|line| match split(line).as_slice() {
            [name, uuid, kind, active] if kind == WIFI => Some(Profile {
                name: name.clone(),
                uuid: uuid.clone(),
                ssid: name.clone(),
                active: active == "yes",
            }),
            _ => None,
        })
        .collect()
}

/// `nmcli -t -f DEVICE,TYPE,STATE device`: the first Wi-Fi device and its state.
pub fn device(list: &str) -> Option<(String, String)> {
    list.lines().find_map(|line| match split(line).as_slice() {
        [name, kind, state] if kind == "wifi" => Some((name.clone(), state.clone())),
        _ => None,
    })
}

fn nmcli(settings: &Settings, args: &[&str]) -> Result<String, String> {
    settings.inner.system.run("nmcli", args)
}

fn profiles(settings: &Settings) -> Result<Vec<Profile>, String> {
    let mut all = connections(&nmcli(
        settings,
        &["-t", "-f", "NAME,UUID,TYPE,ACTIVE", "connection", "show"],
    )?);
    for profile in &mut all {
        if let Ok(ssid) = nmcli(
            settings,
            &[
                "-t",
                "-g",
                "802-11-wireless.ssid",
                "connection",
                "show",
                "uuid",
                &profile.uuid,
            ],
        ) {
            let ssid = split(ssid.trim_end_matches('\n')).concat();
            if !ssid.is_empty() {
                profile.ssid = ssid;
            }
        }
    }
    Ok(all)
}

/// The signal in words.
fn strength(signal: u8) -> &'static str {
    match signal {
        70.. => "Strong",
        45.. => "Good",
        25.. => "Fair",
        _ => "Weak",
    }
}

/// The signal as an icon: one to three arcs.
fn bars(signal: u8) -> &'static str {
    match signal {
        67.. => "wifi-3",
        34.. => "wifi-2",
        _ => "wifi-1",
    }
}

/// The network in use (its signal, the address it gave), for the big tile
/// and the home tile.
pub fn status(
    device: Option<&(String, String)>,
    networks: &[Network],
    address: Option<&str>,
) -> Status {
    let Some((_, state)) = device else {
        return Status::new("", "No Wi-Fi adapter", "").summary("No adapter");
    };
    match (networks.iter().find(|n| n.active), state.as_str()) {
        (Some(n), _) => {
            let mut detail = format!("{} · {} %", strength(n.signal), n.signal);
            if let Some(address) = address {
                detail = format!("{detail} · {address}");
            }
            Status {
                good: true,
                ..Status::new("CONNECTED", n.ssid.clone(), detail).summary(format!(
                    "{} · {}",
                    n.ssid,
                    strength(n.signal).to_lowercase()
                ))
            }
        }
        (None, s) if s.starts_with("connecting") => Status::new("CONNECTING", "Connecting…", ""),
        (None, "unavailable") => Status::new("OFF", "Wi-Fi is off", ""),
        _ => Status::new("NOT CONNECTED", "No network", "Choose one from the list")
            .summary("Not connected"),
    }
}

/// The rows: the networks in range with what OK offers on each, saved
/// ones out of range, and a new scan.
pub fn rows(
    device: Option<&(String, String)>,
    networks: &[Network],
    profiles: &[Profile],
    managed: &[String],
) -> Vec<Row> {
    if device.is_none() {
        return vec![Row::info("status", "Wi-Fi", "No Wi-Fi adapter")];
    }
    let saved = |ssid: &str| profiles.iter().find(|p| p.ssid == ssid);
    let is_managed = |profile: &Profile| managed.contains(&profile.name);
    let mut rows = Vec::new();
    if !networks.is_empty() {
        rows.push(Row::heading("in-range", "Networks in range"));
    }
    for network in networks {
        let profile = saved(&network.ssid);
        let mut actions = Vec::new();
        let mut note = None;
        if !network.active {
            let mut connect = Action::new("connect", "Connect", Value::Null);
            match profile {
                Some(p) => connect.value = json!({"uuid": p.uuid, "ssid": network.ssid}),
                None => {
                    connect.value = json!({"ssid": network.ssid, "security": network.security});
                    if network.secure() {
                        connect.label = "Connect…".into();
                        connect.password = true;
                    }
                }
            }
            actions.push(connect);
        }
        match profile {
            Some(p) if is_managed(p) => {
                note = Some("This network is set in the NixOS configuration".to_owned())
            }
            Some(p) => actions.push(Action {
                confirm: Some(format!("Really forget {}?", network.ssid)),
                ..Action::new(
                    "forget",
                    "Forget",
                    json!({"uuid": p.uuid, "ssid": network.ssid}),
                )
            }),
            None => {}
        }
        let state = if network.active {
            "Connected"
        } else if profile.is_some() {
            "Saved"
        } else if network.secure() {
            "Secured"
        } else {
            "Open"
        };
        let mut row = Row::menu(
            &format!("net:{}", network.ssid),
            network.ssid.clone(),
            state,
            actions,
        )
        .icon(bars(network.signal))
        .trail(if network.secure() { "lock" } else { "" })
        .current(network.active);
        row.note = note;
        rows.push(row);
    }
    let away: Vec<&Profile> = profiles
        .iter()
        .filter(|p| !networks.iter().any(|n| n.ssid == p.ssid))
        .collect();
    if !away.is_empty() {
        rows.push(Row::heading("away", "Saved, not in range"));
    }
    for profile in away {
        let mut row = Row::info(
            &format!("saved:{}", profile.uuid),
            profile.ssid.clone(),
            "Not in range",
        );
        if is_managed(profile) {
            row.note = Some("This network is set in the NixOS configuration".into());
        } else {
            row.actions.push(Action {
                confirm: Some(format!("Really forget {}?", profile.ssid)),
                ..Action::new(
                    "forget",
                    "Forget",
                    json!({"uuid": profile.uuid, "ssid": profile.ssid}),
                )
            });
        }
        rows.push(row);
    }
    rows.push(
        Row::button(
            "scan",
            "Search for networks",
            "",
            Action::new("scan", "Search", Value::Null),
        )
        .icon("refresh"),
    );
    rows
}

/// The device's IPv4 address (without the prefix length).
fn address(settings: &Settings, device: &str) -> Option<String> {
    let text = nmcli(
        settings,
        &["-t", "-g", "IP4.ADDRESS", "device", "show", device],
    )
    .ok()?;
    let first = text
        .split(['|', '\n'])
        .map(str::trim)
        .find(|a| !a.is_empty())?;
    Some(first.split('/').next().unwrap_or(first).to_owned())
}

pub fn page(settings: &Settings, defaults: &Defaults) -> Page {
    let (status, rows) = (|| -> Result<(Status, Vec<Row>), String> {
        let device = device(&nmcli(
            settings,
            &["-t", "-f", "DEVICE,TYPE,STATE", "device"],
        )?);
        let Some(found) = device.as_ref() else {
            return Ok((status(None, &[], None), rows(None, &[], &[], &[])));
        };
        let networks = networks(&nmcli(
            settings,
            &[
                "-t",
                "-f",
                "IN-USE,SSID,SIGNAL,SECURITY",
                "device",
                "wifi",
                "list",
                "--rescan",
                "no",
            ],
        )?);
        let address = networks
            .iter()
            .any(|n| n.active)
            .then(|| address(settings, &found.0))
            .flatten();
        Ok((
            status(device.as_ref(), &networks, address.as_deref()),
            rows(
                device.as_ref(),
                &networks,
                &profiles(settings)?,
                &defaults.wifi_profiles,
            ),
        ))
    })()
    .unwrap_or_else(|e| {
        eprintln!("settings: wifi: {e}");
        (
            Status::new("", "NetworkManager does not answer", "").summary("Not available"),
            vec![Row::info(
                "status",
                "Wi-Fi",
                "NetworkManager does not answer",
            )],
        )
    });
    Page {
        section: Section::Wifi,
        status,
        rows,
        hint: "OK connects or forgets a network · a password comes from the on-screen keyboard or your phone · Back returns to the tiles".into(),
        prompt: None,
        notice: None,
    }
}

static SECRETS: AtomicU64 = AtomicU64::new(0);

/// A file only the user can read, removed when dropped.
struct SecretFile(PathBuf);

impl SecretFile {
    fn new(content: &str) -> Result<Self, String> {
        let dir =
            std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let path = dir.join(format!(
            "tv-wifi-{}-{}.secret",
            std::process::id(),
            SECRETS.fetch_add(1, Ordering::Relaxed)
        ));
        let file = SecretFile(path);
        let mut handle = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&file.0)
            .map_err(|e| format!("cannot write the password file: {e}"))?;
        handle
            .write_all(content.as_bytes())
            .map_err(|e| format!("cannot write the password file: {e}"))?;
        Ok(file)
    }
}

impl Drop for SecretFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The uuid in nmcli's "Connection 'x' (uuid) successfully added."
fn added_uuid(output: &str) -> Option<String> {
    let start = output.rfind('(')? + 1;
    let end = start + output[start..].find(')')?;
    Some(output[start..end].to_owned())
}

/// Why a connection failed, in words for the screen.
fn failure(ssid: &str, error: &str) -> String {
    let lower = error.to_lowercase();
    if lower.contains("secrets were required") || lower.contains("802-1x") || lower.contains("psk")
    {
        format!("Could not connect to {ssid}: wrong password?")
    } else if lower.contains("no network with ssid") {
        format!("{ssid} is out of range")
    } else {
        format!("Could not connect to {ssid}")
    }
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{key} missing"))
}

fn connect(
    settings: &Settings,
    value: &Value,
    secret: Option<&Secret>,
) -> Result<Option<String>, String> {
    let ssid = text(value, "ssid")?;
    if let Ok(uuid) = text(value, "uuid") {
        return nmcli(
            settings,
            &["--wait", WAIT, "connection", "up", "uuid", uuid],
        )
        .map(|_| Some(format!("Connected to {ssid}")))
        .map_err(|e| failure(ssid, &e));
    }
    let Some(Secret(password)) = secret else {
        return nmcli(
            settings,
            &["--wait", WAIT, "device", "wifi", "connect", ssid],
        )
        .map(|_| Some(format!("Connected to {ssid}")))
        .map_err(|e| failure(ssid, &e));
    };
    let password: String = password.chars().filter(|c| !c.is_control()).collect();
    if !(8..=63).contains(&password.chars().count()) {
        return Err("A Wi-Fi password has 8 to 63 characters".into());
    }
    let network = Network {
        ssid: ssid.to_owned(),
        signal: 0,
        security: value
            .get("security")
            .and_then(Value::as_str)
            .unwrap_or("WPA2")
            .to_owned(),
        active: false,
    };
    let added = nmcli(
        settings,
        &[
            "connection",
            "add",
            "type",
            "wifi",
            "con-name",
            ssid,
            "ssid",
            ssid,
            "wifi-sec.key-mgmt",
            network.key_mgmt(),
            // Not before it has its password (an attempt without one fails).
            "connection.autoconnect",
            "no",
        ],
    )
    .map_err(|e| {
        eprintln!("settings: wifi: adding {ssid}: {e}");
        format!("Could not save {ssid}")
    })?;
    let uuid = added_uuid(&added).ok_or_else(|| format!("Could not save {ssid}"))?;
    let file = SecretFile::new(&format!("802-11-wireless-security.psk:{password}\n"))?;
    let path = file.0.to_string_lossy().into_owned();
    let result = nmcli(
        settings,
        &[
            "--wait",
            WAIT,
            "connection",
            "up",
            "uuid",
            &uuid,
            "passwd-file",
            &path,
        ],
    );
    drop(file);
    match result {
        Ok(_) => {
            eprintln!("settings: wifi: connected to a new network");
            if let Err(e) = nmcli(
                settings,
                &[
                    "connection",
                    "modify",
                    "uuid",
                    &uuid,
                    "connection.autoconnect",
                    "yes",
                ],
            ) {
                eprintln!("settings: wifi: autoconnect: {e}");
            }
            Ok(Some(format!("Connected to {ssid}")))
        }
        Err(e) => {
            if let Err(e) = nmcli(settings, &["connection", "delete", "uuid", &uuid]) {
                eprintln!("settings: wifi: removing the failed profile: {e}");
            }
            Err(failure(ssid, &e))
        }
    }
}

pub fn apply(
    settings: &Settings,
    defaults: &Defaults,
    action: &str,
    value: &Value,
    secret: Option<&Secret>,
) -> Result<Option<String>, String> {
    match action {
        "scan" => {
            if let Err(e) = nmcli(settings, &["device", "wifi", "rescan"]) {
                eprintln!("settings: wifi: rescan: {e}");
            }
            // The list fills in while the scan runs.
            std::thread::sleep(std::time::Duration::from_secs(if cfg!(test) {
                0
            } else {
                4
            }));
            Ok(None)
        }
        "connect" => connect(settings, value, secret),
        "forget" => {
            let uuid = text(value, "uuid")?;
            let profile = profiles(settings)?.into_iter().find(|p| p.uuid == uuid);
            match profile {
                None => Ok(None),
                Some(p) if defaults.wifi_profiles.contains(&p.name) => {
                    Err(format!("{} is set in the NixOS configuration", p.ssid))
                }
                Some(p) => nmcli(settings, &["connection", "delete", "uuid", uuid])
                    .map(|_| Some(format!("Forgot {}", p.ssid)))
                    .map_err(|e| {
                        eprintln!("settings: wifi: forget: {e}");
                        format!("Could not forget {}", p.ssid)
                    }),
            }
        }
        _ => Err(format!("unknown action {action}")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::fixture;
    use super::*;

    const LIST: &str = "*:Home\\:Net:78:WPA2\n:Home\\:Net:40:WPA2\n:Cafe:55:\n:--:30:WPA2\n:Neighbour:62:WPA1 WPA2\n:Modern:20:WPA3\n";
    const CONNECTIONS: &str = "wifi:1111:802-11-wireless:no\nHome\\:Net:2222:802-11-wireless:yes\nWired:3333:802-3-ethernet:yes\nOld:4444:802-11-wireless:no\n";

    #[test]
    fn splits_terse_fields() {
        assert_eq!(split("a\\:b:c\\\\d:"), ["a:b", "c\\d", ""]);
    }

    #[test]
    fn one_entry_per_network_the_one_in_use_first() {
        let all = networks(LIST);
        let names: Vec<_> = all.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(names, ["Home:Net", "Neighbour", "Cafe", "Modern"]);
        assert!(all[0].active && all[0].signal == 78);
        assert!(!all[2].secure() && all[1].secure());
        assert_eq!(all[3].key_mgmt(), "sae");
        assert_eq!(all[1].key_mgmt(), "wpa-psk");
    }

    #[test]
    fn rows_offer_what_fits_each_network() {
        let mut profiles = connections(CONNECTIONS);
        assert_eq!(profiles.len(), 3);
        profiles[0].ssid = "Neighbour".into();
        let device = ("wlan0".to_owned(), "connected".to_owned());
        let rows = rows(Some(&device), &networks(LIST), &profiles, &["wifi".into()]);
        assert_eq!(rows[0].kind, super::super::Kind::Heading);
        let home = &rows[1];
        assert_eq!(home.value, "Connected");
        assert!(home.current && home.trail == "lock" && home.icon == "wifi-3");
        assert_eq!(
            home.actions
                .iter()
                .map(|a| a.action.as_str())
                .collect::<Vec<_>>(),
            ["forget"]
        );
        let neighbour = &rows[2];
        assert_eq!(neighbour.value, "Saved");
        assert_eq!(
            neighbour.actions.len(),
            1,
            "a NixOS profile cannot be forgotten"
        );
        assert_eq!(neighbour.actions[0].value["uuid"], "1111");
        assert!(neighbour.note.is_some());
        let cafe = &rows[3];
        assert!(!cafe.actions[0].password, "open");
        let modern = &rows[4];
        assert!(modern.actions[0].password);
        assert!(cafe.trail.is_empty() && modern.trail == "lock");
        assert_eq!(rows[5].kind, super::super::Kind::Heading);
        let old = &rows[6];
        assert_eq!(
            (old.label.as_str(), old.value.as_str()),
            ("Old", "Not in range")
        );
        assert_eq!(old.actions[0].action, "forget");
        assert_eq!(rows.last().unwrap().id, "scan");
        assert_eq!(
            super::rows(None, &[], &[], &[])[0].value,
            "No Wi-Fi adapter"
        );
    }

    #[test]
    fn the_status_names_the_network_in_use() {
        let device = ("wlan0".to_owned(), "connected".to_owned());
        let status = status(Some(&device), &networks(LIST), Some("192.168.1.20"));
        assert!(status.good);
        assert_eq!(status.title, "Home:Net");
        assert_eq!(status.detail, "Strong · 78 % · 192.168.1.20");
        assert_eq!(status.summary, "Home:Net · strong");
        let idle = ("wlan0".to_owned(), "disconnected".to_owned());
        assert_eq!(
            super::status(Some(&idle), &[], None).summary,
            "Not connected"
        );
        assert_eq!(super::status(None, &[], None).title, "No Wi-Fi adapter");
    }

    #[test]
    fn the_address_comes_from_nmcli() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        fake.answer(
            "nmcli -t -g IP4.ADDRESS device show wlan0",
            "192.168.77.12/24 | 10.0.0.2/8\n",
        );
        assert_eq!(
            address(&settings, "wlan0").as_deref(),
            Some("192.168.77.12")
        );
    }

    #[test]
    fn a_new_network_gets_its_password_through_a_private_file() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        fake.answer(
            "nmcli connection add*",
            "Connection 'Modern' (abcd-ef) successfully added.\n",
        );
        let secret = Secret("correct horse".into());
        let notice = connect(
            &settings,
            &json!({"ssid": "Modern", "security": "WPA3"}),
            Some(&secret),
        )
        .unwrap();
        assert_eq!(notice.as_deref(), Some("Connected to Modern"));
        let log = fake.log();
        assert!(log.iter().all(|l| !l.contains("correct horse")), "{log:?}");
        assert!(log[0].contains("wifi-sec.key-mgmt sae"), "{log:?}");
        let up = log
            .iter()
            .find(|l| l.contains("connection up uuid abcd-ef passwd-file"))
            .unwrap();
        let file = up.rsplit(' ').next().unwrap();
        assert!(!std::path::Path::new(file).exists(), "removed after use");
    }

    #[test]
    fn a_failed_connection_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        fake.answer(
            "nmcli connection add*",
            "Connection 'X' (u-1) successfully added.\n",
        );
        fake.fail(
            "nmcli --wait 45 connection up*",
            "Error: Connection activation failed: Secrets were required, but not provided",
        );
        let error = connect(
            &settings,
            &json!({"ssid": "X"}),
            Some(&Secret("wrongpass".into())),
        )
        .unwrap_err();
        assert_eq!(error, "Could not connect to X: wrong password?");
        assert!(fake.ran("nmcli connection delete uuid u-1"));
        let short = connect(
            &settings,
            &json!({"ssid": "X"}),
            Some(&Secret("short".into())),
        )
        .unwrap_err();
        assert!(short.contains("8 to 63"));
    }

    #[test]
    fn forgetting_spares_nixos_profiles() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        fake.answer(
            "nmcli -t -f NAME,UUID,TYPE,ACTIVE connection show",
            CONNECTIONS,
        );
        let defaults = settings.defaults();
        let error = apply(
            &settings,
            &defaults,
            "forget",
            &json!({"uuid": "1111"}),
            None,
        )
        .unwrap_err();
        assert!(error.contains("NixOS"), "{error}");
        assert!(!fake.ran("nmcli connection delete"));
        let done = apply(
            &settings,
            &defaults,
            "forget",
            &json!({"uuid": "4444"}),
            None,
        )
        .unwrap();
        assert_eq!(done.as_deref(), Some("Forgot Old"));
        assert!(fake.ran("nmcli connection delete uuid 4444"));
    }
}
