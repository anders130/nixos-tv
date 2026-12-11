//! The audio output: PipeWire's sinks (`pw-dump`), the default one chosen
//! with `wpctl set-default` (WirePlumber keeps it across restarts), and
//! where the volume keys go (`tv.volume.mode`).

use serde_json::{Value, json};

use super::{Action, Page, Row, Section, Settings, Status};
use crate::prefs::Defaults;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sink {
    pub id: u64,
    pub name: String,
    pub description: String,
    pub kind: &'static str,
    pub default: bool,
}

fn kind(props: &Value) -> &'static str {
    let text = |key: &str| {
        props
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_lowercase()
    };
    let name = text("node.name");
    if text("device.api") == "bluez5" || name.contains("bluez") {
        "Bluetooth"
    } else if name.contains("hdmi") || text("node.description").contains("hdmi") {
        "HDMI"
    } else if text("device.api") == "alsa" || name.starts_with("alsa_output") {
        "Analog"
    } else {
        "Other"
    }
}

/// The audio sinks in `pw-dump`'s objects, the default one marked.
pub fn sinks(dump: &Value) -> Vec<Sink> {
    let objects = dump.as_array().map(Vec::as_slice).unwrap_or_default();
    let default = objects
        .iter()
        .filter(|o| o.pointer("/props/metadata.name").and_then(Value::as_str) == Some("default"))
        .flat_map(|o| {
            o.get("metadata")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .find(|m| m.get("key").and_then(Value::as_str) == Some("default.audio.sink"))
        .and_then(|m| {
            let value = m.get("value")?;
            match value {
                Value::String(text) => serde_json::from_str::<Value>(text)
                    .ok()?
                    .get("name")?
                    .as_str()
                    .map(str::to_owned),
                other => other.get("name")?.as_str().map(str::to_owned),
            }
        });
    objects
        .iter()
        .filter_map(|o| {
            let props = o.pointer("/info/props")?;
            if props.get("media.class").and_then(Value::as_str) != Some("Audio/Sink") {
                return None;
            }
            let name = props.get("node.name").and_then(Value::as_str)?.to_owned();
            Some(Sink {
                id: o.get("id")?.as_u64()?,
                description: props
                    .get("node.description")
                    .or_else(|| props.get("node.nick"))
                    .and_then(Value::as_str)
                    .unwrap_or(&name)
                    .to_owned(),
                kind: kind(props),
                default: default.as_deref() == Some(name.as_str()),
                name,
            })
        })
        .collect()
}

/// Where the volume keys go, in a few words.
fn keys(volume: &str) -> &'static str {
    if volume == "cec" {
        "volume on the TV"
    } else {
        "volume on this box"
    }
}

/// Every sink, the one in use marked; OK makes one the default.
pub fn rows(sinks: &[Sink]) -> Vec<Row> {
    if sinks.is_empty() {
        return vec![Row::info("none", "Output", "No audio outputs")];
    }
    let mut rows = vec![Row::heading("outputs", "Play the sound on")];
    for sink in sinks {
        rows.push(
            Row::button(
                &format!("sink:{}", sink.name),
                sink.description.clone(),
                sink.kind,
                Action {
                    current: sink.default,
                    ..Action::new("use", "Use", json!(sink.id))
                },
            )
            .icon("sound")
            .current(sink.default),
        );
    }
    rows
}

/// The sink in use and where the volume keys go.
pub fn status(sinks: &[Sink], volume: &str) -> Status {
    match sinks.iter().find(|s| s.default) {
        Some(sink) => {
            let detail = format!("{} · {}", sink.kind, keys(volume));
            Status::new("NOW", sink.description.clone(), detail.clone()).summary(detail)
        }
        None => Status::new("", "No audio output", keys(volume)).summary("No output"),
    }
}

/// The bottom line: what the volume keys do.
fn hint(volume: &str) -> String {
    if volume == "cec" {
        "The volume keys go to the TV or audio system (HDMI-CEC) · OK plays the sound on an output"
            .into()
    } else {
        "The volume keys change this box's volume (PipeWire) · OK plays the sound on an output"
            .into()
    }
}

fn list(settings: &Settings) -> Result<Vec<Sink>, String> {
    let dump = settings.inner.system.run("pw-dump", &[])?;
    let value: Value = serde_json::from_str(&dump).map_err(|e| format!("pw-dump: {e}"))?;
    Ok(sinks(&value))
}

pub fn page(settings: &Settings, defaults: &Defaults) -> Page {
    let sinks = list(settings).unwrap_or_else(|e| {
        eprintln!("settings: audio: {e}");
        Vec::new()
    });
    Page {
        section: Section::Audio,
        status: status(&sinks, &defaults.volume),
        rows: rows(&sinks),
        hint: hint(&defaults.volume),
        prompt: None,
        notice: None,
    }
}

pub fn apply(settings: &Settings, action: &str, value: &Value) -> Result<Option<String>, String> {
    if action != "use" {
        return Err(format!("unknown action {action}"));
    }
    let id = value.as_u64().ok_or("no sink")?;
    let sink = list(settings)?
        .into_iter()
        .find(|s| s.id == id)
        .ok_or("That output is gone")?;
    settings
        .inner
        .system
        .run("wpctl", &["set-default", &id.to_string()])
        .map_err(|e| {
            eprintln!("settings: audio: {e}");
            format!("Could not switch to {}", sink.description)
        })?;
    Ok(Some(format!("Sound from {}", sink.description)))
}

#[cfg(test)]
mod tests {
    use super::super::fake::fixture;
    use super::*;

    fn dump() -> Value {
        json!([
            {"id": 0, "type": "PipeWire:Interface:Metadata", "props": {"metadata.name": "default"},
             "metadata": [{"subject": 0, "key": "default.audio.sink", "type": "Spa:String:JSON", "value": {"name": "alsa_output.hdmi-stereo"}}]},
            {"id": 41, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Sink", "node.name": "alsa_output.hdmi-stereo", "node.description": "Built-in Audio Digital Stereo (HDMI)", "device.api": "alsa"}}},
            {"id": 42, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Sink", "node.name": "bluez_output.AA_BB.1", "node.description": "Headphones", "device.api": "bluez5"}}},
            {"id": 43, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Sink", "node.name": "alsa_output.analog-stereo", "node.description": "Headphone jack", "device.api": "alsa"}}},
            {"id": 44, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Stream/Output/Audio", "node.name": "mpv"}}}
        ])
    }

    #[test]
    fn finds_sinks_and_their_kind() {
        let all = sinks(&dump());
        let kinds: Vec<_> = all.iter().map(|s| (s.id, s.kind, s.default)).collect();
        assert_eq!(
            kinds,
            [
                (41, "HDMI", true),
                (42, "Bluetooth", false),
                (43, "Analog", false)
            ]
        );
        let rows = rows(&all);
        assert_eq!(rows[0].label, "Play the sound on");
        assert_eq!(rows[1].value, "HDMI");
        assert!(rows[1].current && !rows[2].current);
        assert!(rows[2].direct && rows[2].actions[0].value == json!(42));
        let status = status(&all, "cec");
        assert_eq!(status.title, "Built-in Audio Digital Stereo (HDMI)");
        assert_eq!(status.summary, "HDMI · volume on the TV");
    }

    #[test]
    fn the_default_as_a_json_string() {
        let mut dump = dump();
        dump[0]["metadata"][0]["value"] = json!("{\"name\":\"alsa_output.analog-stereo\"}");
        assert!(sinks(&dump)[2].default);
    }

    #[test]
    fn switches_with_wpctl() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        fake.answer("pw-dump", &dump().to_string());
        let notice = apply(&settings, "use", &json!(43)).unwrap();
        assert_eq!(notice.as_deref(), Some("Sound from Headphone jack"));
        assert!(fake.ran("wpctl set-default 43"));
        assert!(apply(&settings, "use", &json!(99)).is_err());
    }
}
