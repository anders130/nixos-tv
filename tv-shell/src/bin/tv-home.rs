use std::process::ExitCode;
use std::time::Duration;

use tv_launcherd::client;
use tv_launcherd::paths;
use tv_launcherd::protocol::{Event, Request};
use tv_launcherd::sway::{Sway, Windows};
use tv_launcherd::units;

const CONNECT_FOR: Duration = Duration::from_millis(500);
const REPLY_WITHIN: Duration = Duration::from_secs(5);

/// Home: the launcher comes back and the app goes to the background. Without
/// an answering daemon it brings the launcher back itself, so Home always
/// gets there. `tv-home --gone <unit id>` is how an ending app unit tells
/// the daemon (its `ExecStopPost`); `tv-home --thaw` (its `ExecStop`) thaws
/// the app so it can take the stop signal. `tv-home --power` is Home with
/// the launcher's power menu open.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let request = match args.as_slice() {
        [] => Request::Home,
        [flag] if flag == "--thaw" => {
            if let Err(e) = units::thaw_own_unit() {
                eprintln!("tv-home: thaw: {e}");
            }
            return ExitCode::SUCCESS;
        }
        [flag] if flag == "--power" => Request::PowerMenu,
        [flag, id] if flag == "--gone" => Request::Gone { id: id.clone() },
        _ => {
            eprintln!("usage: tv-home [--power | --gone <unit id> | --thaw]");
            return ExitCode::from(2);
        }
    };
    match client::request(&paths::socket(), &request, CONNECT_FOR, REPLY_WITHIN) {
        Ok(Event::Home) => return ExitCode::SUCCESS,
        Ok(other) => eprintln!("tv-home: daemon replied {other:?}, showing the launcher myself"),
        Err(e) => eprintln!("tv-home: {e}, showing the launcher myself"),
    }
    Sway::from_env().focus_launcher();
    ExitCode::SUCCESS
}
