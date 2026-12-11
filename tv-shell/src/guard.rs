//! The launcher's workspace holds the launcher and nothing else. Sway's
//! `assign` rules send every other window to the backstage, but a rule can
//! miss (a window that maps before it has an app id, a later move), and
//! sway would then tile the app next to the launcher. So on every window
//! event the daemon looks again and moves any other window on the
//! launcher's workspace to the backstage output, where the starting watch
//! finds it as usual.

use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::sway::{Sway, children, is_launcher, is_view, receive};

const SUBSCRIBE: u32 = 2;
const RETRY: Duration = Duration::from_secs(1);

/// The windows sharing a workspace with the launcher, by container id.
pub fn strays(tree: &Value) -> Vec<i64> {
    let mut found = Vec::new();
    visit(tree, &mut found);
    found
}

fn visit(node: &Value, found: &mut Vec<i64>) {
    if node.get("type").and_then(Value::as_str) == Some("workspace") {
        let mut views = Vec::new();
        collect(node, &mut views);
        if views.iter().any(|view| is_launcher(view)) {
            found.extend(
                views
                    .iter()
                    .filter(|view| !is_launcher(view))
                    .filter_map(|view| view.get("id").and_then(Value::as_i64)),
            );
        }
        return;
    }
    for child in children(node) {
        visit(child, found);
    }
}

fn collect<'a>(node: &'a Value, views: &mut Vec<&'a Value>) {
    if is_view(node) {
        views.push(node);
    }
    for child in children(node) {
        collect(child, views);
    }
}

fn sweep(sway: &Sway, backstage: &str) {
    let Some(tree) = sway.tree() else { return };
    for id in strays(&tree) {
        eprintln!("guard: window {id} was next to the launcher, moving it to the backstage");
        sway.run(&format!(
            "[con_id={id}] move container to output \"{backstage}\""
        ));
    }
}

fn follow(sway: &Sway, backstage: &str) -> Result<(), String> {
    let mut events = sway.send(SUBSCRIBE, r#"["window"]"#, None)?;
    receive(&mut events)?;
    sweep(sway, backstage);
    loop {
        receive(&mut events)?;
        sweep(sway, backstage);
    }
}

pub fn run(sway: &Sway) {
    let Some(backstage) = sway.backstage().map(str::to_owned) else {
        eprintln!("guard: no backstage output (TV_LAUNCHERD_BACKSTAGE), not guarding");
        return;
    };
    loop {
        if let Err(e) = follow(sway, &backstage) {
            eprintln!("guard: sway events: {e}");
        }
        thread::sleep(RETRY);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_windows_beside_the_launcher_are_strays() {
        let tree = json!({"type": "root", "nodes": [
            {"type": "output", "name": "HEADLESS-1", "nodes": [
                {"type": "workspace", "name": "apps", "nodes": [
                    {"id": 7, "pid": 70, "app_id": "org.moonfin.linux", "nodes": []},
                ]},
            ]},
            {"type": "output", "name": "HDMI-A-1", "nodes": [
                {"type": "workspace", "name": "home", "nodes": [
                    {"id": 4, "pid": 40, "app_id": "tv.launcher", "nodes": []},
                    {"id": 9, "type": "con", "nodes": [
                        {"id": 5, "pid": 50, "app_id": null, "nodes": []},
                    ]},
                ], "floating_nodes": [
                    {"id": 6, "pid": 60, "app_id": "other.app", "nodes": []},
                ]},
                {"type": "workspace", "name": "app-youtube", "nodes": [
                    {"id": 8, "pid": 80, "app_id": null, "window_properties": {"class": "x"}, "nodes": []},
                ]},
            ]},
        ]});
        assert_eq!(strays(&tree), [5, 6]);
    }
}
