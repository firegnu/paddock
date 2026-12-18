use super::*;

#[test]
fn v1_reads_only_complete_bounded_response_frames() {
    let ready = [4, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 1, 0, 0, 0];
    let mut encoded = Vec::new();
    let frame = Frame(READY, 0, vec![1, 0, 0, 0]);
    frame.write(&mut encoded).unwrap();
    assert_eq!(encoded, ready);
    assert_eq!(Frame::read(&mut &ready[..]).unwrap(), frame);
    for len in 0..ready.len() {
        assert!(Frame::read(&mut &ready[..len]).is_err());
    }
    for (offset, byte) in [(0, 10), (0, SPEAK as u8), (12, 3), (4, 1), (10, 16)] {
        let mut invalid = ready;
        invalid[offset] = byte;
        assert_eq!(
            Frame::read(&mut &invalid[..]).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

fn connected(mode: Mode, now: Instant) -> (Engine, mpsc::Sender<Frame>, mpsc::Receiver<Frame>) {
    let (send, requests) = mpsc::channel();
    let (responses, receive) = mpsc::channel();
    let mut engine = Engine::open("", mode);
    engine.progress = now;
    engine.pipes = Some(Pipes {
        send,
        receive,
        child: None,
        report: None,
    });
    (engine, responses, requests)
}

#[test]
fn independent_deadlines_until_ready_first_pcm_progress_and_cancel_ack() {
    let start = Instant::now();
    let at = |s| start + Duration::from_secs(s);
    for mode in [Mode::Asr, Mode::Tts] {
        let (mut engine, _output, _input) = connected(mode, start);
        assert!(!engine.request(vec![], start));
        let startup = 120;
        assert_eq!(engine.poll(at(startup - 1)), None);
        assert_eq!(engine.poll(at(startup)), Some(Event::Failed("timeout")));
        assert!(!engine.enabled());

        for (chunks, cancel) in [(0, false), (0, true), (5, false)] {
            if chunks > 0 && mode == Mode::Asr {
                continue;
            }
            let (mut engine, output, _input) = connected(mode, start);
            output.send(Frame(READY, 0, vec![1, 0, 0, 0])).unwrap();
            assert_eq!(engine.poll(start), None);
            assert!(engine.request(vec![1; 3200], start));
            for n in 1..=chunks {
                output.send(Frame(PCM, 1, vec![1, 2])).unwrap();
                assert_eq!(engine.poll(at(2 * n)), Some(Event::Pcm(vec![1, 2])));
            }
            if cancel {
                engine.cancel(start);
            }
            let limit = chunks * 2 + if cancel { 5 } else { 3 };
            assert_eq!(engine.poll(at(limit - 1)), None);
            assert_eq!(engine.poll(at(limit)), Some(Event::Failed("timeout")));
            assert!(!engine.enabled());
        }
    }
}

#[test]
fn frames_already_received_count_before_the_deadline() {
    // A caller that polls late (a busy thread, or a test waiting on the other
    // engine first) must not time out on a frame that is already waiting.
    let start = Instant::now();
    let at = |s| start + Duration::from_secs(s);
    for mode in [Mode::Asr, Mode::Tts] {
        let (mut engine, output, _input) = connected(mode, start);
        output.send(Frame(READY, 0, vec![1, 0, 0, 0])).unwrap();
        assert_eq!(engine.poll(at(200)), None);
        assert!(engine.ready());
        assert!(engine.request(vec![1; 3200], at(200)));
        if mode == Mode::Tts {
            output.send(Frame(PCM, 1, vec![1, 2])).unwrap();
            assert_eq!(engine.poll(at(210)), Some(Event::Pcm(vec![1, 2])));
            output.send(Frame(DONE, 1, vec![])).unwrap();
        } else {
            output.send(Frame(DONE, 1, b"ok".to_vec())).unwrap();
        }
        assert!(matches!(engine.poll(at(220)), Some(Event::Done(_))));
        assert!(engine.ready());
    }
}

fn next(engine: &mut Engine) -> Option<Event> {
    loop {
        let event = engine.poll(Instant::now());
        if event.is_some() || engine.ready() || !engine.enabled() {
            return event;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "installed paddock-voice and models, no input or output devices"]
fn installed_voice_silent_smoke() {
    let program = "~/.local/bin/paddock-voice";
    let mut asr = Engine::open(program, Mode::Asr);
    let mut tts = Engine::open(program, Mode::Tts);
    let pid = |engine: &Engine| engine.pipes.as_ref().unwrap().child.as_ref().unwrap().id();
    let pids = [pid(&asr), pid(&tts)];
    let start = Instant::now();
    for engine in [&mut asr, &mut tts] {
        assert_eq!(next(engine), None);
        assert!(engine.ready());
        eprintln!("READY after {:?}", start.elapsed());
    }
    assert!(
        tts.fallback.is_some(),
        "the clone voice started, not Serena"
    );
    for text in [
        "这是无声测试。",
        "这是无声测试的第二句，分成几段合成，用来量相邻两帧之间最长等了多久。",
    ] {
        assert!(asr.request(vec![0; 32000], Instant::now()));
        if asr.voiceprint() {
            assert_eq!(next(&mut asr), Some(Event::NoSpeech));
        } else {
            assert!(matches!(next(&mut asr), Some(Event::Done(_))));
        }
        let at = Instant::now();
        assert!(tts.request(text.as_bytes().to_owned(), at));
        let (mut blocks, mut last, mut gap) = (0, at, Duration::ZERO);
        while let Some(event) = next(&mut tts) {
            if matches!(event, Event::Pcm(_)) {
                blocks += 1;
                gap = gap.max(last.elapsed());
                last = Instant::now();
                if blocks == 1 {
                    eprintln!("first PCM after {:?}", at.elapsed());
                }
            } else {
                assert!(matches!(event, Event::Done(_)));
                break;
            }
        }
        assert!(blocks > 0 && tts.ready());
        eprintln!(
            "ASR settled, TTS {blocks} blocks then DONE after {:?}, longest wait {gap:?}",
            at.elapsed()
        );
    }
    for (engine, data) in [
        (&mut asr, vec![0; 32000]),
        (&mut tts, "取消这一条测试。".as_bytes().to_owned()),
    ] {
        assert!(engine.request(data, Instant::now()));
        if engine.mode == Mode::Tts {
            assert!(matches!(next(engine), Some(Event::Pcm(_))));
        }
        engine.cancel(Instant::now());
        assert_eq!(next(engine), None);
        assert!(engine.ready());
        eprintln!("cancel settled");
    }
    drop((asr, tts));
    wait_for_exit();
    for pid in pids {
        // SAFETY: signal zero only checks existence of the PID we just launched.
        assert_eq!(unsafe { libc::kill(pid as _, 0) }, -1);
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
        eprintln!("child {pid} exited");
    }
}

pub(in crate::voice) struct Fake {
    output: mpsc::Sender<Frame>,
    input: mpsc::Receiver<Frame>,
}

impl Fake {
    pub fn new(mode: Mode) -> (Engine, Self) {
        let (engine, output, input) = connected(mode, Instant::now());
        (engine, Self { output, input })
    }
    pub fn logged(mode: Mode, log: PathBuf) -> (Engine, Self) {
        let (mut engine, child) = Self::new(mode);
        engine.log = Some(log);
        (engine, child)
    }
    pub fn ready(&self) {
        self.output.send(Frame(READY, 0, vec![1, 0, 0, 0])).unwrap();
    }
    pub fn ready_v2(&self, enrolled: bool) {
        let mut data = 2u32.to_le_bytes().to_vec();
        if enrolled {
            data.extend(1u32.to_le_bytes());
        }
        self.output.send(Frame(READY, 0, data)).unwrap();
    }
    pub fn reject(&self, id: u32, reason: &str) {
        self.output
            .send(Frame(REJECTED, id, reason.as_bytes().to_vec()))
            .unwrap();
    }
    pub fn block(&self, id: u32) {
        self.output.send(Frame(PCM, id, vec![1, 2])).unwrap();
    }
    pub fn done(&self, id: u32, text: &str) {
        self.output
            .send(Frame(DONE, id, text.as_bytes().to_vec()))
            .unwrap();
    }
    pub fn fail(&self, id: u32) {
        self.output
            .send(Frame(FAILED, id, b"inference".to_vec()))
            .unwrap();
    }
    pub fn busy(&self, id: u32) {
        self.output
            .send(Frame(FAILED, id, b"busy".to_vec()))
            .unwrap();
    }
    pub fn request(&self, id: u32) -> Vec<u8> {
        let Frame(kind, sent, data) = self.input.try_recv().unwrap();
        assert_eq!(id, sent);
        assert!(matches!(kind, TRANSCRIBE | SPEAK));
        data
    }
    pub fn cancelled(&self, id: u32) {
        assert_eq!(self.input.try_recv().unwrap(), Frame(CANCEL, id, vec![]));
    }
    pub fn quiet(&self) {
        assert!(self.input.try_recv().is_err());
    }
}

pub(crate) fn fake_program(name: &str) -> std::path::PathBuf {
    use std::{path::PathBuf, sync::OnceLock};
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    let binary = BINARY.get_or_init(|| {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!(
                "fake-voice-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        std::fs::create_dir(&dir).unwrap();
        let bin = dir.join("fake");
        assert!(
            Command::new("rustc")
                .args(["--edition=2024", "src/voice/engine/fake.rs", "-o"])
                .arg(&bin)
                .status()
                .unwrap()
                .success()
        );
        bin
    });
    let path = binary.with_file_name(name);
    std::os::unix::fs::symlink(binary, &path).unwrap();
    path
}

#[test]
fn voice_child_waits_for_the_shared_spawn_guard() {
    let program = fake_program("guard");
    let (send, events) = mpsc::channel();
    let guard = crate::command::spawn_guard();
    let worker = thread::spawn(move || {
        send.send(()).unwrap();
        let engine = Engine::open(program.to_str().unwrap(), Mode::Asr);
        send.send(()).unwrap();
        engine
    });
    events.recv().unwrap();
    let while_locked = events.recv_timeout(Duration::from_millis(100));
    drop(guard);
    let mut engine = worker.join().unwrap();
    assert_eq!(next(&mut engine), None);
    assert!(engine.ready());
    drop(engine);
    wait_for_exit();
    assert_eq!(while_locked, Err(mpsc::RecvTimeoutError::Timeout));
}

#[test]
fn voiceprint_ready_accepts_v1_and_v2_but_only_asr_can_be_enrolled() {
    for (mode, name) in [(Mode::Asr, "asr"), (Mode::Tts, "tts")] {
        for version in ["v1", "v2", "enrolled", "v1-flag", "zero-flag", "short-flag"] {
            let program = fake_program(&format!("{version}-{name}"));
            let mut engine = Engine::open(program.to_str().unwrap(), mode);
            let valid =
                matches!(version, "v1" | "v2") || version == "enrolled" && mode == Mode::Asr;
            assert_eq!(
                next(&mut engine),
                (!valid).then_some(Event::Failed(if version == "enrolled" {
                    "protocol"
                } else {
                    "disconnected"
                })),
                "{version}-{name}"
            );
            assert_eq!(engine.ready(), valid);
            assert_eq!(engine.enabled(), valid);
        }
    }
    wait_for_exit();
}

#[test]
fn voiceprint_rejections_release_the_slot_only_for_valid_reasons_and_mode() {
    let program = fake_program("reject-asr");
    let mut engine = Engine::open(program.to_str().unwrap(), Mode::Asr);
    assert_eq!(next(&mut engine), None);
    for expected in [Event::NoSpeech, Event::SpeakerMismatch] {
        assert!(engine.request(vec![0; 3200], Instant::now()));
        assert_eq!(next(&mut engine), Some(expected));
        assert!(engine.ready());
    }
    assert!(engine.request(vec![0; 3200], Instant::now()));
    assert_eq!(next(&mut engine), Some(Event::Done("ok".into())));
    drop(engine);

    for (name, mode) in [
        ("legacy-asr", Mode::Asr),
        ("unexpected-asr", Mode::Asr),
        ("unexpected-tts", Mode::Tts),
        ("unknown-asr", Mode::Asr),
        ("empty-asr", Mode::Asr),
    ] {
        let program = fake_program(name);
        let mut engine = Engine::open(program.to_str().unwrap(), mode);
        assert_eq!(next(&mut engine), None);
        assert!(engine.request(vec![1; 3200], Instant::now()));
        let reason = match name {
            "unknown-asr" | "empty-asr" => "disconnected",
            _ => "protocol",
        };
        assert_eq!(next(&mut engine), Some(Event::Failed(reason)), "{name}");
        assert!(!engine.enabled());
    }
    wait_for_exit();
}

#[test]
fn failing_child_does_not_affect_its_sibling() {
    for (mode, other, name) in [(Mode::Asr, Mode::Tts, "asr"), (Mode::Tts, Mode::Asr, "tts")] {
        assert!(!Engine::open("/nonexistent/paddock-voice", mode).enabled());
        for fault in ["missing", "exit", "version", "crash", "busy"] {
            let program = fake_program(&format!("{fault}-{name}"));
            let mut bad = Engine::open(program.to_str().unwrap(), mode);
            let mut good = Engine::open(program.to_str().unwrap(), other);
            if matches!(fault, "crash" | "busy") {
                assert_eq!(next(&mut bad), None);
                assert!(bad.request(vec![1; 3200], Instant::now()));
            }
            let reason = match fault {
                "missing" => "missing_files",
                "busy" => "busy",
                _ => "disconnected",
            };
            assert_eq!(next(&mut bad), Some(Event::Failed(reason)));
            assert!(!bad.enabled());
            assert_eq!(bad.status(), Status::Off);
            if mode == Mode::Tts {
                // Startup failures try Serena once; failures after READY do not.
                let tried = match fault {
                    "crash" | "busy" => "clone\n",
                    _ => "clone\nserena\n",
                };
                assert_eq!(speakers(&program), tried, "{fault}");
            }
            assert!(!bad.request(vec![1; 3200], Instant::now()));
            assert_eq!(next(&mut good), None);
            assert_eq!(good.status(), Status::Ready);
            for _ in 0..2 {
                assert!(good.request(vec![1; 3200], Instant::now()));
                assert!(!good.request(vec![1; 3200], Instant::now()));
                if other == Mode::Tts {
                    assert_eq!(next(&mut good), Some(Event::Pcm(vec![1, 2])));
                }
                assert!(matches!(next(&mut good), Some(Event::Done(_))));
            }
        }
    }
    wait_for_exit();
}

fn speakers(program: &std::path::Path) -> String {
    std::fs::read_to_string(program.with_extension("speakers")).unwrap_or_default()
}

#[test]
fn tts_starts_the_clone_voice_and_falls_back_to_serena_only_before_ready() {
    let program = fake_program("serena-missing-tts");
    let mut engine = Engine::open(program.to_str().unwrap(), Mode::Tts);
    assert_eq!(engine.status(), Status::Starting);
    assert_eq!(next(&mut engine), None);
    assert!(engine.ready());
    assert_eq!(engine.status(), Status::Ready);
    assert_eq!(speakers(&program), "clone\n");

    for fault in ["missing", "exit", "version", "enrolled", "silent"] {
        let program = fake_program(&format!("clone-{fault}-tts"));
        let mut engine = Engine::open(program.to_str().unwrap(), Mode::Tts);
        if fault == "silent" {
            while speakers(&program).is_empty() {
                thread::sleep(Duration::from_millis(5));
            }
            let start = engine.progress;
            assert_eq!(engine.poll(start + Duration::from_secs(119)), None);
            assert!(engine.starting() && engine.fallback.is_some());
            assert_eq!(engine.poll(start + Duration::from_secs(120)), None);
        }
        assert_eq!(next(&mut engine), None, "{fault}");
        assert!(engine.ready(), "{fault}");
        assert_eq!(engine.status(), Status::Serena, "{fault}");
        assert_eq!(speakers(&program), "clone\nserena\n", "{fault}");
        assert!(engine.request("好".as_bytes().to_owned(), Instant::now()));
        assert_eq!(next(&mut engine), Some(Event::Pcm(vec![1, 2])));
        assert_eq!(next(&mut engine), Some(Event::Done(String::new())));
    }

    // Both voices failing at startup, and failures after READY, are in
    // failing_child_does_not_affect_its_sibling.
    wait_for_exit();
}

#[test]
fn shutdown_lets_the_clone_voice_finish_its_segment() {
    let program = fake_program("linger-tts");
    let mut engine = Engine::open(program.to_str().unwrap(), Mode::Tts);
    assert_eq!(next(&mut engine), None);
    drop(engine);
    wait_for_exit();
    assert!(program.with_extension("exited").exists());
}

#[test]
fn shutdown_reaps_a_child_even_when_the_stdin_writer_is_blocked() {
    let path = fake_program("hang-asr");
    let mut engine = Engine::open(path.to_str().unwrap(), Mode::Asr);
    assert_eq!(next(&mut engine), None);
    let pid = engine.pipes.as_ref().unwrap().child.as_ref().unwrap().id();
    assert!(engine.request(vec![0; 960000], Instant::now()));
    drop(engine);
    wait_for_exit();
    // SAFETY: signal zero checks only the child we launched.
    assert_eq!(unsafe { libc::kill(pid as _, 0) }, -1);
    assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
}

/// Fault names repeat other tests', so these live in a directory of their own.
fn logged(name: &str, mode: Mode) -> (Engine, PathBuf) {
    let binary = fs::read_link(fake_program(&format!("logged-{name}"))).unwrap();
    let dir = binary.with_file_name(format!("logged-{name}.d"));
    fs::create_dir(&dir).unwrap();
    let program = dir.join(name);
    std::os::unix::fs::symlink(&binary, &program).unwrap();
    let log = program.with_extension("logs").join("voice.log");
    let engine = Engine::open_logged(program.to_str().unwrap(), mode, Some(log.clone()));
    (engine, log)
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn eventually(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(30), "{what}");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn failures_log_the_side_stage_reason_and_how_the_child_ended() {
    let cases: [(&str, Mode, bool, &[&str]); 8] = [
        (
            "missing-asr",
            Mode::Asr,
            false,
            &[
                "DOWN side=asr stage=starting reason=missing_files",
                "EXIT side=asr code=1",
            ],
        ),
        (
            "missing-tts",
            Mode::Tts,
            false,
            &[
                "SERENA side=tts reason=missing_files",
                "EXIT side=tts code=1",
                "DOWN side=tts speaker=serena stage=starting reason=missing_files",
                "EXIT side=tts code=1",
            ],
        ),
        (
            "idle-tts",
            Mode::Tts,
            false,
            &[
                "DOWN side=tts speaker=clone stage=idle reason=disconnected",
                "EXIT side=tts code=3",
            ],
        ),
        (
            "term-asr",
            Mode::Asr,
            false,
            &[
                "DOWN side=asr stage=idle reason=disconnected",
                "EXIT side=asr signal=15",
            ],
        ),
        (
            "crash-tts",
            Mode::Tts,
            true,
            &[
                "DOWN side=tts speaker=clone stage=request reason=disconnected",
                "EXIT side=tts code=0",
            ],
        ),
        (
            "busy-asr",
            Mode::Asr,
            true,
            &[
                "DOWN side=asr stage=request reason=busy",
                "EXIT side=asr code=0",
            ],
        ),
        (
            "invalid-asr",
            Mode::Asr,
            false,
            &[
                "DOWN side=asr stage=starting reason=invalid_voiceprint",
                "EXIT side=asr code=1",
            ],
        ),
        (
            "clone-exit-tts",
            Mode::Tts,
            false,
            &[
                "SERENA side=tts reason=disconnected",
                "EXIT side=tts code=0",
            ],
        ),
    ];
    for (name, mode, request, expected) in cases {
        let (mut engine, log) = logged(name, mode);
        if request {
            assert_eq!(next(&mut engine), None, "{name}");
            assert!(engine.request(vec![1; 3200], Instant::now()));
        }
        while engine.enabled() && !(name == "clone-exit-tts" && engine.ready()) {
            engine.poll(Instant::now());
            thread::sleep(Duration::from_millis(5));
        }
        drop(engine);
        // Another test may be joining this reaper: wait for its line, not for the handle.
        let exits = expected.iter().filter(|l| l.starts_with("EXIT")).count();
        eventually(name, || read(&log).matches(" EXIT ").count() == exits);
        let text = read(&log);
        // A reaper writes EXIT on its own thread, so only DOWN and SERENA are in order.
        let mut lines: Vec<&str> = text
            .lines()
            .map(|line| line.split_once(' ').unwrap().1)
            .collect();
        let mut expected = expected.to_vec();
        let order = |lines: &[&str]| -> Vec<String> {
            lines
                .iter()
                .filter(|l| !l.starts_with("EXIT"))
                .map(|l| l.to_string())
                .collect()
        };
        assert_eq!(order(&lines), order(&expected), "{name}");
        lines.sort();
        expected.sort();
        assert_eq!(lines, expected, "{name}");
    }
}

#[test]
fn a_timed_out_child_is_killed_and_logged_as_killed() {
    let (mut engine, log) = logged("stuck-tts", Mode::Tts);
    assert_eq!(next(&mut engine), None);
    let start = Instant::now();
    assert!(engine.request("好".as_bytes().to_owned(), start));
    assert_eq!(
        engine.poll(start + Duration::from_secs(3)),
        Some(Event::Failed("timeout"))
    );
    eventually("killed", || read(&log).contains(" EXIT "));
    let text = read(&log);
    assert!(
        text.contains("DOWN side=tts speaker=clone stage=request reason=timeout\n"),
        "{text}"
    );
    assert!(text.ends_with(" EXIT side=tts killed\n"), "{text}");
}

#[test]
fn normal_shutdown_logs_no_failure_but_keeps_the_child_stderr() {
    for mode in [Mode::Asr, Mode::Tts] {
        let side = if mode == Mode::Asr { "asr" } else { "tts" };
        let (mut engine, log) = logged(&format!("linger-{side}"), mode);
        assert_eq!(next(&mut engine), None);
        assert!(engine.ready());
        drop(engine);
        wait_for_exit();
        assert_eq!(read(&log), "", "{side}");
        let stderr = log.with_file_name("voice-engine.log");
        eventually("stderr saved", || read(&stderr).len() > 256 * 1024);
        let text = read(&stderr);
        let first = text.lines().next().unwrap();
        assert!(
            first.ends_with(&format!(" {side} fake {side} ready")),
            "{first}"
        );
        // Long output without line breaks is split, never held whole in memory.
        assert!(text.lines().all(|line| line.len() < 4200));
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&stderr).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn saved_stderr_rotates_past_one_megabyte() {
    let program = fake_program("rotate-asr");
    let dir = program.with_extension("logs");
    fs::create_dir(&dir).unwrap();
    let stderr = dir.join("voice-engine.log");
    fs::write(&stderr, vec![b'o'; 1024 * 1024 + 1]).unwrap();
    let mut engine = Engine::open_logged(
        program.to_str().unwrap(),
        Mode::Asr,
        Some(dir.join("voice.log")),
    );
    assert_eq!(next(&mut engine), None);
    eventually("rotated", || {
        dir.join("voice-engine.log.1").exists() && read(&stderr).contains("fake asr ready")
    });
    assert_eq!(
        fs::metadata(dir.join("voice-engine.log.1")).unwrap().len(),
        1024 * 1024 + 1
    );
    drop(engine);
    wait_for_exit();
}

#[test]
fn without_a_program_nothing_is_logged() {
    let program = fake_program("unused-asr");
    let log = program.with_extension("logs").join("voice.log");
    for mode in [Mode::Asr, Mode::Tts] {
        let mut engine = Engine::open_logged("", mode, Some(log.clone()));
        assert!(!engine.request(vec![1], Instant::now()));
        assert_eq!(engine.poll(Instant::now()), None);
    }
    assert!(!log.parent().unwrap().exists());
}

#[test]
fn a_program_that_cannot_start_is_logged() {
    let log = fake_program("nospawn-asr")
        .with_extension("logs")
        .join("voice.log");
    for mode in [Mode::Asr, Mode::Tts] {
        let engine = Engine::open_logged("/nonexistent/paddock-voice", mode, Some(log.clone()));
        assert!(!engine.enabled());
        assert_eq!(engine.status(), Status::Off);
    }
    let lines: Vec<String> = read(&log)
        .lines()
        .map(|line| line.split_once(' ').unwrap().1.to_owned())
        .collect();
    assert_eq!(
        lines,
        [
            "DOWN side=asr stage=starting reason=spawn",
            "DOWN side=tts speaker=clone stage=starting reason=spawn",
        ]
    );
}
