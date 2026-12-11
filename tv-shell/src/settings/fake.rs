//! A stand-in for the host: canned answers by command line (a key ending in
//! `*` matches by prefix), a log of what ran, sway's outputs.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::{Settings, System};
use crate::config::Config;
use crate::hub::Hub;

#[derive(Default)]
pub struct Fake {
    pub answers: Mutex<BTreeMap<String, Result<String, String>>>,
    pub log: Mutex<Vec<String>>,
    pub outputs: Mutex<Value>,
}

impl Fake {
    pub fn answer(&self, command: &str, output: &str) {
        self.answers
            .lock()
            .unwrap()
            .insert(command.into(), Ok(output.into()));
    }

    pub fn fail(&self, command: &str, error: &str) {
        self.answers
            .lock()
            .unwrap()
            .insert(command.into(), Err(error.into()));
    }

    pub fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    pub fn ran(&self, prefix: &str) -> bool {
        self.log().iter().any(|l| l.starts_with(prefix))
    }
}

pub struct FakeSystem(pub Arc<Fake>);

impl System for FakeSystem {
    fn run(&self, program: &str, args: &[&str]) -> Result<String, String> {
        let line = std::iter::once(program)
            .chain(args.iter().copied())
            .collect::<Vec<_>>()
            .join(" ");
        self.0.log.lock().unwrap().push(line.clone());
        let answers = self.0.answers.lock().unwrap();
        if let Some(answer) = answers.get(&line) {
            return answer.clone();
        }
        answers
            .iter()
            .find(|(k, _)| k.ends_with('*') && line.starts_with(k.trim_end_matches('*')))
            .map_or_else(|| Ok(String::new()), |(_, v)| v.clone())
    }

    fn outputs(&self) -> Result<Value, String> {
        Ok(self.0.outputs.lock().unwrap().clone())
    }

    fn sway(&self, command: &str) -> Result<(), String> {
        self.0.log.lock().unwrap().push(format!("sway {command}"));
        Ok(())
    }
}

pub fn settings_section() -> Value {
    json!({
        "enable": true,
        "sections": ["wifi", "audio", "display", "standby", "screensaver", "about"],
        "power": true,
        "idleStandby": 0,
        "screensaver": {"enable": true, "delay": 600},
        "display": {"mode": null},
        "wifi": {"profiles": ["wifi"]},
        "volume": "cec"
    })
}

pub fn fixture(dir: &std::path::Path) -> (Settings, Arc<Fake>) {
    let fake = Arc::new(Fake::default());
    let hub = Hub::new(Config {
        settings: settings_section(),
        ..Config::default()
    });
    let settings = Settings::new(
        hub,
        Box::new(FakeSystem(Arc::clone(&fake))),
        dir.join("state/tv/settings.json"),
        dir.join("display-defaults.json"),
    );
    (settings, fake)
}
