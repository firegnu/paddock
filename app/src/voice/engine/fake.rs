//! Standalone peer for the pipe and lock tests. Only synthetic data.
use std::io::{self, Read, Write};

fn send(kind: u32, id: u32, data: &[u8]) {
    let mut out = io::stdout().lock();
    for word in [kind, id, data.len() as u32] {
        out.write_all(&word.to_le_bytes()).unwrap();
    }
    out.write_all(data).unwrap();
    out.flush().unwrap();
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let program = std::path::Path::new(&args[0]);
    let name = program.file_name().unwrap().to_str().unwrap();
    let mode = &args[1];
    assert_eq!(args[2], "--models");
    assert_eq!(
        std::path::Path::new(&args[3]),
        std::env::home_dir()
            .unwrap()
            .join(".local/share/paddock-voice/models")
    );
    let speaker = if mode == "tts" {
        let rest: Vec<&str> = args[4..].iter().map(String::as_str).collect();
        let speaker = match rest[..] {
            ["--speaker", "clone", "--effects", "off"] => "clone",
            ["--speaker", "serena", "--effects", "on"] => "serena",
            _ => panic!("{rest:?}"),
        };
        // One write per line: a fallback may start while the clone process is still alive.
        std::fs::File::options()
            .append(true)
            .create(true)
            .open(program.with_extension("speakers"))
            .unwrap()
            .write_all(format!("{speaker}\n").as_bytes())
            .unwrap();
        speaker
    } else {
        assert_eq!(mode, "asr");
        assert_eq!(args.len(), 4);
        ""
    };
    if name == "lock" {
        writeln!(
            std::fs::File::options()
                .append(true)
                .create(true)
                .open(program.with_extension(mode))
                .unwrap(),
            "{}",
            std::process::id()
        )
        .unwrap();
    }
    let fault = name.strip_suffix(mode).unwrap_or("");
    // "clone-<fault>" and "serena-<fault>" apply the fault to that speaker only.
    let fault = match fault.split_once('-') {
        Some((only @ ("clone" | "serena"), rest)) => {
            if only == speaker {
                rest
            } else {
                ""
            }
        }
        _ => fault,
    };
    let ready: &[u8] = match fault {
        "missing-" => {
            send(8, 0, b"missing_files");
            std::process::exit(1);
        }
        "invalid-" => {
            send(8, 0, b"invalid_voiceprint");
            std::process::exit(1);
        }
        "exit-" => return,
        "silent-" => {
            std::thread::sleep(std::time::Duration::from_secs(10));
            return;
        }
        "version-" => &[3, 0, 0, 0],
        "v2-" | "unexpected-" => &[2, 0, 0, 0],
        "enrolled-" | "reject-" | "unknown-" | "empty-" => &[2, 0, 0, 0, 1, 0, 0, 0],
        "v1-flag-" => &[1, 0, 0, 0, 1, 0, 0, 0],
        "zero-flag-" => &[2, 0, 0, 0, 0, 0, 0, 0],
        "short-flag-" => &[2, 0, 0, 0, 1],
        _ => &[1, 0, 0, 0],
    };
    writeln!(io::stderr(), "fake {mode} ready").unwrap();
    io::stderr().write_all(&vec![b'x'; 256 * 1024]).unwrap();
    send(4, 0, ready);
    match fault {
        "hang-" => {
            std::thread::sleep(std::time::Duration::from_secs(10));
            return;
        }
        // Never exits by itself: only the reaper's kill ends it.
        "stuck-" => loop {
            std::thread::sleep(std::time::Duration::from_secs(60));
        },
        // Gone while idle, by itself or by a signal.
        "idle-" => std::process::exit(3),
        "term-" => {
            // SIGTERM, not abort: no crash report on the developer's machine.
            std::process::Command::new("kill")
                .arg(std::process::id().to_string())
                .status()
                .unwrap();
            std::thread::sleep(std::time::Duration::from_secs(10));
            return;
        }
        _ => {}
    }
    let mut input = io::stdin().lock();
    let mut header = [0; 12];
    while input.read_exact(&mut header).is_ok() {
        let word = |i: usize| u32::from_le_bytes(header[i..i + 4].try_into().unwrap());
        let id = word(4);
        let mut body = vec![0; word(8) as usize];
        input.read_exact(&mut body).unwrap();
        match fault {
            "crash-" => return,
            "busy-" => send(8, id, b"busy"),
            _ if word(0) == 3 => send(7, id, &[]),
            "reject-" if id == 1 => send(9, id, b"no_speech"),
            "reject-" if id == 2 => send(9, id, b"speaker_mismatch"),
            "unexpected-" | "legacy-" => send(9, id, b"speaker_mismatch"),
            "unknown-" => send(9, id, b"mismatch"),
            "empty-" => send(9, id, b""),
            _ if mode == "asr" => {
                assert_eq!(word(0), 1);
                send(6, id, b"ok");
            }
            _ => {
                assert_eq!(word(0), 2);
                send(5, id, &[1, 2]);
                send(6, id, &[]);
            }
        }
    }
    if fault == "linger-" {
        // Like the clone voice finishing its current segment after stdin closes.
        std::thread::sleep(std::time::Duration::from_secs(2));
        std::fs::write(program.with_extension("exited"), "").unwrap();
    }
}
