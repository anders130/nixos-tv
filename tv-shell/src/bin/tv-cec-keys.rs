use std::io::BufRead;
use std::process::ExitCode;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Instant;

use tv_launcherd::cec_keys::{Device, Hold, Line, all_keys, key_for, parse};

const NAME: &str = "TV CEC remote";

/// The TV's remote keys from tv-power's CEC monitor (stdin: `press <ui
/// command>` and `release` lines) as a uinput keyboard with the USB remote's
/// id (`tv-cec-keys <vendor>:<product>`, hex), so keyd maps them like the
/// remote's. Without uinput it only reads its input, so the monitor writing
/// to it keeps running.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((vendor, product)) = args.first().and_then(|id| {
        let (v, p) = id.split_once(':')?;
        Some((
            u16::from_str_radix(v, 16).ok()?,
            u16::from_str_radix(p, 16).ok()?,
        ))
    }) else {
        eprintln!("usage: tv-cec-keys <vendor>:<product>");
        return ExitCode::from(2);
    };
    let mut device = match Device::create(NAME, vendor, product, &all_keys()) {
        Ok(device) => Some(device),
        Err(e) => {
            eprintln!("tv-cec-keys: /dev/uinput: {e}; the TV remote's keys are ignored");
            None
        }
    };
    let (tx, rx) = channel();
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut hold = Hold::default();
    loop {
        let next = match hold.deadline() {
            Some(deadline) => rx.recv_timeout(deadline.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let changes = match next {
            Ok(text) => match parse(&text) {
                Some(Line::Press(ui)) => match key_for(ui) {
                    Some(key) => hold.press(key, Instant::now()),
                    None => Vec::new(),
                },
                Some(Line::Release) => hold.release(),
                None => {
                    eprintln!("tv-cec-keys: bad line: {text}");
                    Vec::new()
                }
            },
            Err(RecvTimeoutError::Timeout) => hold.tick(Instant::now()),
            Err(RecvTimeoutError::Disconnected) => {
                let changes = hold.release();
                send(&mut device, changes);
                return ExitCode::SUCCESS;
            }
        };
        send(&mut device, changes);
    }
}

fn send(device: &mut Option<Device>, changes: Vec<(u16, bool)>) {
    if let Some(device) = device {
        for change in changes {
            if let Err(e) = device.send(change) {
                eprintln!("tv-cec-keys: {e}");
            }
        }
    }
}
