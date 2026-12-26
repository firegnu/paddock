//! How much is left (DESIGN §13 P5-224): what is shown of what `corral quota` and `canter balance
//! --json` say, and when they are asked. The commands here are made up; the real ones never run.
use paddock::quota::{
    CANTER_LIMIT, CANTER_OFTEN, CORRAL_LIMIT, CORRAL_OFTEN, Known, Level, Limit, Pace, Quota,
    read_canter, read_corral, used_up,
};
use serde_json::{Value, json};
use std::{
    os::unix::fs::PermissionsExt as _,
    path::PathBuf,
    time::{Duration, Instant},
};

/// Saturday, 26 December 2026, 13:20 UTC.
const NOW: f64 = 1_798_291_200.0;
const MINUTE: f64 = 60.0;
const HOUR: f64 = 3600.0;
const DAY: f64 = 86_400.0;
const LONG: Duration = Duration::from_secs(10);

/// A command written for a test, gone with it. It notes its arguments beside itself.
struct Fake(PathBuf);

impl Fake {
    fn new(name: &str, script: &str) -> Fake {
        let dir = std::env::temp_dir().join(format!("paddock-quota-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = Fake(dir);
        let text = format!("#!/bin/sh\necho \"$*\" >> \"$(dirname \"$0\")/args\"\n{script}\n");
        std::fs::write(fake.0.join("command"), text).unwrap();
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(fake.0.join("command"), mode).unwrap();
        fake
    }

    fn says(name: &str, said: &str, exit: i32) -> Fake {
        Fake::new(name, &format!("cat <<'END'\n{said}\nEND\nexit {exit}"))
    }

    fn program(&self) -> String {
        self.0.join("command").display().to_string()
    }

    fn asked(&self) -> String {
        std::fs::read_to_string(self.0.join("args")).unwrap_or_default()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn span(minutes: f64, used: Value, resets: Value, at: f64) -> Value {
    json!({"id": "w", "group": null, "minutes": minutes, "used_percent": used, "resets_at": resets, "at": at})
}

fn provider(name: &str, windows: Value) -> Value {
    json!({"name": name, "reason": null, "windows": windows})
}

fn without(name: &str, reason: &str) -> Value {
    json!({"name": name, "reason": reason, "windows": []})
}

/// `quota` after one more `corral quota` that says this of its providers.
fn corral(quota: &mut Quota, name: &str, providers: Value) {
    let said = json!({"ok": true, "now": NOW, "providers": providers});
    let fake = Fake::says(name, &said.to_string(), 0);
    quota.take_corral(read_corral(&fake.program(), LONG));
    assert_eq!(fake.asked(), "quota\n");
}

fn canter(quota: &mut Quota, name: &str, said: Value) {
    let exit = i32::from(said["status"] != "ok");
    let fake = Fake::says(name, &said.to_string(), exit);
    quota.take_canter(read_canter(&fake.program(), LONG));
    assert_eq!(fake.asked(), "balance --json\n");
}

fn money(available: bool, balances: Value, at: f64) -> Value {
    json!({"status": "ok", "provider": "deepseek", "available": available, "balances": balances, "fetchedAt": at * 1000.0})
}

fn cny(total: &str, granted: &str, topped_up: &str) -> Value {
    json!({"currency": "CNY", "total": total, "granted": granted, "toppedUp": topped_up})
}

fn at(quota: &Quota, now: f64) -> Vec<Limit> {
    quota.limits(now, |_| 0)
}

/// The one limit there is.
fn only(quota: &Quota) -> Limit {
    let mut limits = at(quota, NOW);
    assert_eq!(limits.len(), 1, "{limits:?}");
    limits.remove(0)
}

/// What Claude's cell is with these windows.
fn claude(name: &str, windows: Value) -> Limit {
    let mut quota = Quota::default();
    corral(&mut quota, name, json!([provider("claude", windows)]));
    only(&quota)
}

fn deepseek(name: &str, said: Value) -> Limit {
    let mut quota = Quota::default();
    canter(&mut quota, name, said);
    only(&quota)
}

fn rows(limit: &Limit) -> Vec<[&str; 3]> {
    let row = |row: &[String; 3]| -> [&'static str; 3] {
        row.each_ref()
            .map(|part| -> &'static str { part.clone().leak() })
    };
    limit.rows.iter().map(row).collect()
}

#[test]
fn the_fullest_window_is_shown_and_the_mouse_lists_them_all() {
    let read = NOW - 2.0 * MINUTE;
    let soon = json!(NOW + 2.0 * HOUR + 20.0 * MINUTE);
    let monday = json!(NOW + 2.0 * DAY - 4.0 * HOUR - 20.0 * MINUTE);
    let limit = claude(
        "fullest",
        json!([
            span(300.0, json!(62.0), soon.clone(), read),
            span(10080.0, json!(41.0), monday.clone(), read)
        ]),
    );
    assert_eq!((limit.name, limit.level), ("Claude", Level::Plenty));
    assert_eq!((&*limit.amount, &*limit.when), ("62% used", "resets 15:40"));
    assert_eq!(limit.used, Some(0.62));
    assert_eq!((limit.old, &*limit.age), (false, ""));
    assert_eq!(
        rows(&limit),
        [
            ["5 hours", "62%", "resets 15:40"],
            ["Week", "41%", "resets Mon 09:00"]
        ]
    );
    assert_eq!(limit.note, "Read 2 minutes ago");
    // The week is fuller: a later day by its name alone.
    let limit = claude(
        "week",
        json!([
            span(300.0, json!(12.0), soon.clone(), read),
            span(10080.0, json!(41.0), monday.clone(), read)
        ]),
    );
    assert_eq!((&*limit.amount, &*limit.when), ("41% used", "resets Mon"));
    // As full: the one that starts again first, and one that does not say when after it.
    let limit = claude(
        "tie",
        json!([
            span(10080.0, json!(30.0), json!(null), read),
            span(10080.0, json!(30.0), monday, read),
            span(300.0, json!(30.0), soon, read)
        ]),
    );
    assert_eq!((&*limit.amount, &*limit.when), ("30% used", "resets 15:40"));
}

#[test]
fn agys_windows_go_by_their_models_and_no_time_is_guessed() {
    let read = NOW - 4.0 * MINUTE;
    let grouped = |group: &str, mut span: Value| {
        span["group"] = json!(group);
        span
    };
    let windows = json!([
        grouped(
            "Gemini Models",
            span(300.0, json!(20.0), json!(NOW + 3.0 * HOUR), read)
        ),
        grouped(
            "Claude and GPT models",
            span(10080.0, json!(55.0), json!(null), read)
        ),
        grouped(
            "Claude and GPT models",
            span(300.0, json!(null), json!(null), read)
        ),
    ]);
    let mut quota = Quota::default();
    corral(&mut quota, "agy", json!([provider("agy", windows)]));
    let limit = only(&quota);
    assert_eq!(limit.name, "agy");
    assert_eq!((&*limit.amount, &*limit.when), ("55% used", ""));
    assert_eq!(
        rows(&limit),
        [
            ["Gemini, 5 hours", "20%", "resets 16:20"],
            ["Claude and GPT, week", "55%", ""],
            ["Claude and GPT, 5 hours", "Not known", ""]
        ]
    );
}

#[test]
fn it_turns_amber_from_eighty_and_red_when_used_up() {
    let soon = json!(NOW + 2.0 * HOUR + 20.0 * MINUTE);
    let with = |name: &str, used: f64, resets: &Value| {
        claude(name, json!([span(300.0, json!(used), resets.clone(), NOW)]))
    };
    let looks = |limit: &Limit| (limit.level, limit.amount.clone(), limit.when.clone());
    let look = |level, amount: &str, when: &str| (level, amount.to_owned(), when.to_owned());
    for (used, level, amount) in [
        (0.0, Level::Plenty, "0% used"),
        (79.0, Level::Plenty, "79% used"),
        (80.0, Level::Low, "80% used"),
        // Not used up yet, however near.
        (99.7, Level::Low, "99% used"),
    ] {
        let limit = with("levels", used, &soon);
        assert_eq!(looks(&limit), look(level, amount, "resets 15:40"));
        assert!(used_up(&[limit]).is_empty());
    }
    let limit = with("out", 100.0, &soon);
    assert_eq!(looks(&limit), look(Level::UsedUp, "Used up", "back 15:40"));
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    let until = pair("Claude is used up", " until 15:40.");
    assert_eq!(used_up(&[limit]), [until]);
    let limit = with("out-no-time", 100.0, &json!(null));
    assert_eq!(looks(&limit), look(Level::UsedUp, "Used up", ""));
    assert_eq!(used_up(&[limit]), [pair("Claude is used up", ".")]);
}

/// All that is used up has to start again before there is more.
#[test]
fn with_more_than_one_used_up_the_last_to_start_again_counts() {
    let out = |minutes, resets| span(minutes, json!(100.0), resets, NOW);
    let soon = json!(NOW + 2.0 * HOUR + 20.0 * MINUTE);
    let monday = json!(NOW + 2.0 * DAY);
    let both = json!([out(300.0, soon.clone()), out(10080.0, monday)]);
    let limit = claude("both-out", both);
    assert_eq!((&*limit.amount, &*limit.when), ("Used up", "back Mon"));
    assert_eq!(used_up(&[limit])[0].1, " until Mon.");
    // One that does not say when: nobody knows.
    let limit = claude(
        "out-unsaid",
        json!([out(300.0, soon), out(10080.0, json!(null))]),
    );
    assert_eq!((&*limit.amount, &*limit.when), ("Used up", ""));
}

#[test]
fn models_used_up_are_named_while_others_are_left() {
    let agy = |name: &str, windows: [(&str, f64, f64, Value); 4]| {
        let windows = windows.map(|(group, minutes, used, resets)| {
            let mut span = span(minutes, json!(used), resets, NOW);
            span["group"] = json!(group);
            span
        });
        let mut quota = Quota::default();
        corral(&mut quota, name, json!([provider("agy", json!(windows))]));
        only(&quota)
    };
    let (gemini, others) = ("Gemini Models", "Claude and GPT models");
    let soon = json!(NOW + 2.0 * HOUR + 20.0 * MINUTE);
    let later = json!(NOW + 4.0 * HOUR);
    let monday = json!(NOW + 2.0 * DAY);
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());

    let limit = agy(
        "one-group",
        [
            (gemini, 300.0, 100.0, soon.clone()),
            (gemini, 10080.0, 40.0, monday.clone()),
            (others, 300.0, 0.0, json!(null)),
            (others, 10080.0, 99.7, json!(null)),
        ],
    );
    assert_eq!((limit.name, &*limit.label()), ("agy", "agy Gemini"));
    assert_eq!(limit.level, Level::UsedUp);
    assert_eq!((&*limit.amount, &*limit.when), ("Used up", "back 15:40"));
    assert_eq!(
        used_up(&[limit]),
        [pair("agy’s Gemini models are used up", " until 15:40.")]
    );

    // All of them: there is some again when the first has started again, whole.
    let limit = agy(
        "all-groups",
        [
            (gemini, 300.0, 100.0, soon),
            (gemini, 10080.0, 100.0, monday),
            (others, 300.0, 100.0, later),
            (others, 10080.0, 10.0, json!(null)),
        ],
    );
    assert_eq!(limit.label(), "agy");
    assert_eq!((&*limit.amount, &*limit.when), ("Used up", "back 17:20"));
    assert_eq!(used_up(&[limit]), [pair("agy is used up", " until 17:20.")]);
}

#[test]
fn a_balance_is_money_with_its_own_marks() {
    let read = NOW - 4.0 * MINUTE;
    let limit = deepseek(
        "money",
        money(true, json!([cny("86.20", "10.00", "76.20")]), read),
    );
    assert_eq!((limit.name, limit.level), ("DeepSeek", Level::Plenty));
    assert_eq!((&*limit.amount, &*limit.when), ("¥86.20 left", ""));
    assert_eq!(limit.used, None);
    assert_eq!(
        rows(&limit),
        [["Topped up", "¥76.20", ""], ["Granted", "¥10.00", ""]]
    );
    assert_eq!(limit.note, "Read 4 minutes ago");

    let usd = |total: &str| json!({"currency": "USD", "total": total, "granted": "0.00", "toppedUp": total});
    let level = |name: &str, available, balances| {
        let limit = deepseek(name, money(available, balances, read));
        (limit.level, limit.amount)
    };
    let looks = |level, amount: &str| (level, amount.to_owned());
    let ten = |total: &str| json!([cny(total, "0.00", total)]);
    assert_eq!(
        level("low", true, ten("19.99")),
        looks(Level::Low, "¥19.99 left")
    );
    assert_eq!(
        level("enough", true, ten("20.00")),
        looks(Level::Plenty, "¥20.00 left")
    );
    assert_eq!(
        level("empty", false, ten("0.12")),
        looks(Level::UsedUp, "Used up")
    );
    assert_eq!(
        level("usd-low", true, json!([usd("2.99")])),
        looks(Level::Low, "$2.99 left")
    );
    assert_eq!(
        level("usd", true, json!([usd("3.00")])),
        looks(Level::Plenty, "$3.00 left")
    );
    // Both: the yuan, and all of it under the mouse.
    let both = json!([usd("1.00"), cny("50.00", "0.00", "50.00")]);
    let limit = deepseek("both", money(true, both, read));
    assert_eq!(
        (limit.level, &*limit.amount),
        (Level::Plenty, "¥50.00 left")
    );
    assert_eq!(
        rows(&limit),
        [["Topped up", "¥50.00", ""], ["Topped up", "$1.00", ""]]
    );
}

#[test]
fn a_number_an_hour_old_says_so() {
    let resets = json!(NOW + 2.0 * DAY);
    let codex = |name: &str, age: f64, used: f64| {
        let mut quota = Quota::default();
        let windows = json!([span(10080.0, json!(used), resets.clone(), NOW - age)]);
        corral(&mut quota, name, json!([provider("codex", windows)]));
        only(&quota)
    };
    let limit = codex("fresh", HOUR, 35.0);
    assert_eq!(
        (limit.old, &*limit.when, &*limit.age),
        (false, "resets Mon", "")
    );
    let limit = codex("old", 3.0 * HOUR + 60.0, 35.0);
    assert!(limit.old);
    assert_eq!((limit.level, &*limit.amount), (Level::Plenty, "35% used"));
    assert_eq!((&*limit.when, &*limit.age), ("", "3h ago"));
    assert_eq!(limit.note, "Read 3 hours ago");
    let limit = codex("old-low", 3.0 * HOUR + 60.0, 85.0);
    assert_eq!((limit.level, &*limit.age), (Level::Low, "3h ago"));
    // Nothing comes from one used up, and it stays so until it starts again: that is what to say.
    let limit = codex("old-out", 3.0 * HOUR + 60.0, 100.0);
    assert_eq!(limit.level, Level::UsedUp);
    assert_eq!((&*limit.when, &*limit.age), ("back Mon", ""));
    let read = NOW - 26.0 * HOUR;
    let limit = deepseek(
        "old-money",
        money(true, json!([cny("9.00", "0.00", "9.00")]), read),
    );
    assert_eq!((limit.old, &*limit.age), (true, "26h ago"));
}

#[test]
fn what_is_not_known_is_never_nought() {
    let mut quota = Quota::default();
    let blank = span(10080.0, json!(null), json!(null), NOW - 60.0);
    let providers = json!([
        without("claude", "failed"),
        without("codex", "no_data"),
        provider("agy", json!([blank])),
    ]);
    corral(&mut quota, "unknown", providers);
    let failed = json!({"status": "error", "code": "timeout", "message": "DeepSeek did not answer in time."});
    canter(&mut quota, "unknown-money", failed);
    let limits = at(&quota, NOW);
    let names: Vec<_> = limits.iter().map(|limit| limit.name).collect();
    assert_eq!(names, ["Claude", "Codex", "agy", "DeepSeek"]);
    for limit in &limits {
        assert_eq!(
            (limit.level, &*limit.amount),
            (Level::Unknown, "Not known yet")
        );
        assert_eq!((limit.used, &*limit.when, &*limit.age), (None, "", ""));
        assert!(!limit.note.is_empty());
    }
    assert_eq!(limits[1].note, "Shows after Codex’s next reply");
    assert_eq!(rows(&limits[2]), [["Week", "Not known", ""]]);
    assert_eq!(limits[3].note, "DeepSeek did not answer in time.");
    // A code from a newer canter: its message.
    let newer = json!({"status": "error", "code": "moonPhase", "message": "Try at full moon."});
    assert_eq!(deepseek("newer", newer).note, "Try at full moon.");
}

#[test]
fn who_is_not_there_has_no_place() {
    let windows = json!([span(300.0, json!(5.0), json!(null), NOW)]);
    let mut quota = Quota::default();
    assert!(at(&quota, NOW).is_empty());
    let providers = json!([
        without("claude", "not_installed"),
        provider("codex", windows.clone()),
        without("agy", "not_installed"),
    ]);
    corral(&mut quota, "one", providers);
    assert_eq!(only(&quota).name, "Codex");
    // From before the command, or no command at all.
    let usage = r#"{"ok":false,"error":"usage","message":"unknown command"}"#;
    let old = Fake::says("old-corral", usage, 1);
    quota.take_corral(read_corral(&old.program(), LONG));
    assert!(at(&quota, NOW).is_empty());
    corral(&mut quota, "back", json!([provider("codex", windows)]));
    assert_eq!(at(&quota, NOW).len(), 1);
    quota.take_corral(read_corral("/nowhere/corral", LONG));
    assert!(at(&quota, NOW).is_empty());

    let old = Fake::says("old-canter", "unknown option: --json", 1);
    let missing = |code: &str| {
        let said = json!({"status": "error", "code": code, "message": "No."});
        let fake = Fake::says(code, &said.to_string(), 1);
        read_canter(&fake.program(), LONG)
    };
    for read in [
        read_canter(&old.program(), LONG),
        read_canter("/nowhere/canter", LONG),
        missing("notConfigured"),
        missing("serverTooOld"),
    ] {
        assert_eq!(read, Known::Absent);
        quota.take_canter(read);
        assert!(at(&quota, NOW).is_empty());
    }
}

#[test]
fn a_read_that_fails_leaves_the_last_number_to_grow_old() {
    let read = NOW - 10.0 * MINUTE;
    let mut quota = Quota::default();
    let windows = json!([span(300.0, json!(62.0), json!(NOW + 3.0 * HOUR), read)]);
    let gone = without("agy", "not_installed");
    let providers = json!([
        provider("claude", windows),
        without("codex", "no_data"),
        gone
    ]);
    corral(&mut quota, "good", providers);
    let good = money(true, json!([cny("86.20", "0.00", "86.20")]), read);
    canter(&mut quota, "good-money", good);
    let before = at(&quota, NOW);
    assert_eq!(before.len(), 3);

    // The provider's own number, all of corral, and canter.
    let providers = json!([
        without("claude", "failed"),
        without("codex", "no_data"),
        without("agy", "not_installed")
    ]);
    corral(&mut quota, "failed", providers);
    let broken = Fake::says("broken", "no JSON", 1);
    quota.take_corral(read_corral(&broken.program(), LONG));
    let failed = json!({"status": "error", "code": "network", "message": "No network."});
    canter(&mut quota, "failed-money", failed);
    assert_eq!(at(&quota, NOW), before);

    let later = at(&quota, NOW + HOUR);
    assert_eq!((&*later[0].amount, &*later[0].age), ("62% used", "1h ago"));
    assert_eq!(
        (&*later[2].amount, &*later[2].age),
        ("¥86.20 left", "1h ago")
    );
    // Once it has started again the number says nothing, whoever kept it.
    let after = &at(&quota, NOW + 3.0 * HOUR)[0];
    assert_eq!(
        (after.level, &*after.amount),
        (Level::Unknown, "Not known yet")
    );

    // Never read: why, for each of corral's.
    let mut quota = Quota::default();
    quota.take_corral(read_corral(&broken.program(), LONG));
    let limits = at(&quota, NOW);
    assert_eq!(limits.len(), 3);
    assert!(limits.iter().all(|limit| limit.level == Level::Unknown));
}

#[test]
fn a_command_that_hangs_is_given_up() {
    assert_eq!((CORRAL_LIMIT.as_secs(), CANTER_LIMIT.as_secs()), (15, 25));
    let hangs = Fake::new("hangs", "exec sleep 20");
    let began = Instant::now();
    let short = Duration::from_millis(300);
    assert!(read_corral(&hangs.program(), short).is_err());
    let read = read_canter(&hangs.program(), short);
    assert!(matches!(read, Known::Nothing(_)), "{read:?}");
    assert!(began.elapsed() < Duration::from_secs(10));
}

#[test]
fn it_is_asked_now_and_then_and_never_twice_at_once() {
    let start = Instant::now();
    let after = |seconds: u64| (start + Duration::from_secs(seconds), NOW + seconds as f64);
    let mut corral = Pace::default();
    assert!(corral.begin(&CORRAL_OFTEN, false, after(0)));
    // Still out, however long: not asked again.
    assert!(!corral.begin(&CORRAL_OFTEN, true, after(1000)));
    corral.done();
    assert!(corral.begin(&CORRAL_OFTEN, false, after(1000)));
    corral.done();
    // Every five minutes; open, once a minute, and at once if the last is longer ago.
    assert!(!corral.begin(&CORRAL_OFTEN, false, after(1299)));
    assert!(!corral.begin(&CORRAL_OFTEN, true, after(1059)));
    assert!(corral.begin(&CORRAL_OFTEN, true, after(1060)));
    corral.done();
    assert!(corral.begin(&CORRAL_OFTEN, false, after(1360)));

    let mut canter = Pace::default();
    assert!(canter.begin(&CANTER_OFTEN, true, after(0)));
    canter.done();
    assert!(!canter.begin(&CANTER_OFTEN, true, after(299)));
    // The computer slept: only the clock on the wall went on.
    assert!(canter.begin(&CANTER_OFTEN, true, (after(10).0, NOW + 8.0 * HOUR)));
}
