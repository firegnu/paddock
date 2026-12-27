//! Exercise the same activity as the app without opening a window or reading corral.
#[path = "../src/awake/activity.rs"]
mod activity;

fn assertions() -> String {
    let output = std::process::Command::new("/usr/bin/pmset")
        .args(["-g", "assertions"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let pid = format!("pid {}(", std::process::id());
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter(|line| line.contains(&pid))
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n")
}

fn main() {
    let activity = activity::begin();
    let held = assertions();
    println!("held: {held}");
    drop(activity);
    let released = assertions();
    println!(
        "released: {}",
        if released.is_empty() {
            "(none)"
        } else {
            &released
        }
    );
    assert!(held.contains("PreventUserIdleSystemSleep") && held.contains("paddock:"));
    assert!(!held.contains("PreventUserIdleDisplaySleep"));
    assert!(released.is_empty());
}
