use std::process::ExitCode;
use std::time::Duration;

use tv_launcherd::client;
use tv_launcherd::paths;
use tv_launcherd::protocol::{Event, Request};

const CONNECT_FOR: Duration = Duration::from_secs(5);
const REPLY_WITHIN: Duration = Duration::from_secs(120);
const USAGE: &str = "usage: tv-launch [--close | --restart] <app id> | --screensaver on|off";

/// `tv-launch <id>` opens the app, `--close` stops it (it may save first),
/// `--restart` stops it and opens it afresh; `--screensaver on|off` shows or
/// hides the screensaver (swayidle, through `tv-idle`).
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let request = match args.as_slice() {
        [id] if !id.starts_with('-') => Request::Launch { id: id.clone() },
        [flag, id] if flag == "--close" => Request::Close { id: id.clone() },
        [flag, id] if flag == "--restart" => Request::Restart { id: id.clone() },
        [flag, state] if flag == "--screensaver" && (state == "on" || state == "off") => {
            Request::Screensaver {
                active: state == "on",
            }
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match client::request(&paths::socket(), &request, CONNECT_FOR, REPLY_WITHIN) {
        Ok(Event::Launched { .. } | Event::Closed { .. } | Event::Screensaver { .. }) => {
            ExitCode::SUCCESS
        }
        Ok(Event::Error { message, .. }) | Err(message) => {
            eprintln!("tv-launch: {message}");
            ExitCode::FAILURE
        }
        Ok(other) => {
            eprintln!("tv-launch: unexpected reply {other:?}");
            ExitCode::FAILURE
        }
    }
}
