use super::*;
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, time::SystemTime};

struct Fake {
    dir: PathBuf,
    client: Client,
}

impl Fake {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("paddock-hub-{}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let program = dir.join("corral");
        fs::write(&program, r#"#!/bin/sh
set -eu
cd "$(dirname "$0")"
echo "$1" >> calls
case "$1" in
  ls)
    if test -f missing; then echo '{"agents":[]}'
    elif test -f collision; then echo '{"agents":[{"name":"paddock/voice"}]}'
    else echo '{"agents":[{"name":"paddock/other","instance":"one","labels":{"voice":"hub"}}]}'; fi ;;
  start)
    shift
    printf '%s\n' "$@" >> started
    rm missing
    echo '{"ok":true,"name":"paddock/voice"}' ;;
  status)
    test "$2" = paddock/other
    if test -f busy; then
      rm busy
      echo '{"instance":"one","labels":{"voice":"hub"},"state":"working"}'
    elif test -f steer; then
      echo '{"labels":{"voice":"hub"},"state":"working","capabilities":{"steer":1}}'
    else echo '{"labels":{"voice":"hub"},"state":"idle"}'; fi ;;
  send)
    if test -f refused; then
      code=$(cat refused)
      rm refused
      if test "$code" = unsupported_steer; then
        test "$4" = --steer
        rm steer
      fi
      echo "{\"ok\":false,\"error\":\"$code\"}"
      exit 7
    fi
    test "$#" = 3 || test "$#" = 4
    printf '%s|%s|%s\n' "$2" "$3" "${4-}" >> sent
    echo '{"ok":true}' ;;
  *) exit 1 ;;
esac
"#).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
        Self {
            dir,
            client: Client::local(program.to_str().unwrap()),
        }
    }

    fn send(&self, text: Option<&str>) -> Vec<&'static str> {
        let (tx, rx) = mpsc::channel();
        deliver(
            &self.client,
            &self.dir.join("voice"),
            text,
            &AtomicBool::new(false),
            &tx,
        );
        rx.try_iter().collect()
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.dir.join(file)).unwrap_or_default()
    }

    fn mark(&self, file: &str) {
        fs::write(self.dir.join(file), "").unwrap();
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).unwrap();
    }
}

#[test]
fn only_the_voice_label_identifies_a_hub() {
    let mut agent = Agent {
        name: "paddock/voice".into(),
        ..Agent::default()
    };
    assert!(!is_hub(&agent));
    agent.name = "anything".into();
    agent.labels.insert("voice".into(), "hub".into());
    assert!(is_hub(&agent));
    let f = Fake::new("collision");
    f.mark("collision");
    assert!(!f.send(Some("私下的话")).is_empty());
    assert_eq!(f.read("calls"), "ls\n");
}

#[test]
fn starts_only_if_missing_and_restarts_after_an_external_stop() {
    let f = Fake::new("start");
    f.mark("missing");
    assert!(f.send(None).is_empty());
    let expected = format!(
        "paddock/voice\n--cwd\n{}\n--label\nvoice=hub\n--\ncanter\n--yolo\n",
        f.dir.join("voice").display()
    );
    assert_eq!(f.read("started"), expected);
    let rules = f.dir.join("voice/AGENTS.md");
    let canonical = fs::read_to_string(&rules).unwrap();
    assert!(canonical.contains("corral send"));
    let stamp = SystemTime::UNIX_EPOCH;
    fs::File::open(&rules).unwrap().set_modified(stamp).unwrap();
    assert!(f.send(None).is_empty());
    f.mark("steer");
    assert!(f.send(None).is_empty());
    assert_eq!(f.read("started"), expected);
    f.mark("missing");
    assert!(f.send(Some("原话")).is_empty());
    assert_eq!(f.read("started"), expected.repeat(2));
    assert_eq!(fs::metadata(&rules).unwrap().modified().unwrap(), stamp);
    fs::write(&rules, "old").unwrap();
    f.mark("missing");
    assert!(f.send(None).is_empty());
    assert_eq!(fs::read_to_string(&rules).unwrap(), canonical);
    assert_eq!(f.read("sent"), "paddock/other|原话|--steer\n");
}

#[test]
fn waits_for_idle_or_steers_and_preserves_the_exact_argument() {
    let f = Fake::new("delivery");
    f.mark("busy");
    assert!(f.send(Some(" 有空吗？ ' $x ")).is_empty());
    assert_eq!(f.read("calls").matches("status").count(), 2);
    f.mark("steer");
    assert!(f.send(Some("然后。")).is_empty());
    assert_eq!(
        f.read("sent"),
        "paddock/other| 有空吗？ ' $x |\npaddock/other|然后。|--steer\n"
    );
    assert!(f.read("started").is_empty());
}

#[test]
fn an_unsupported_steer_waits_for_idle_and_sends_normally() {
    let f = Fake::new("unsupported");
    f.mark("steer");
    fs::write(f.dir.join("refused"), "unsupported_steer").unwrap();
    assert!(f.send(Some("等一等")).iter().any(|s| s.contains("空下来")));
    assert_eq!(f.read("sent"), "paddock/other|等一等|\n");
}

#[test]
fn retries_not_idle_but_does_not_override_a_person_or_a_pause() {
    let f = Fake::new("refused");
    for (code, reason) in [
        ("not_idle", "空下来"),
        ("human_active", "输入"),
        ("paused", "暂停"),
    ] {
        fs::write(f.dir.join("refused"), code).unwrap();
        let notices = f.send(Some(code));
        assert_eq!(notices.len(), 1);
        assert!(notices[0].contains(reason));
    }
    assert_eq!(f.read("sent"), "paddock/other|not_idle|\n");
}
