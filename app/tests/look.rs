//! Looking at pictures before a merge (DESIGN §13 P5-221): what is read of what a controller put
//! out and what is refused, when it waits for the user, the words the controller gets, and that it
//! gets them once.
use paddock::{
    kanban_loop::Delivery,
    look::{self, Answer, Going, Item, Note, Ring, Sends, Verdict},
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// A repository with a folder of pictures, gone with it.
struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str) -> Repo {
        let dir = std::env::temp_dir().join(format!("paddock-{name}-{}", std::process::id()));
        let repo = Repo(dir);
        fs::create_dir_all(repo.folder()).unwrap();
        repo
    }

    fn folder(&self) -> PathBuf {
        self.0.join(".git/paddock/look/P1-1")
    }

    fn look(&self, text: &str) -> Item {
        fs::write(self.folder().join("look.json"), text).unwrap();
        self.item()
    }

    fn round(&self, round: u32) -> Item {
        self.look(&format!(
            r#"{{"id":"P1-1","round":{round},"title":"Icons","pictures":[{{"name":"Side","after":"a.png"}}]}}"#
        ))
    }

    fn item(&self) -> Item {
        look::find(&self.0).pop().expect("the task is listed")
    }

    fn picture(&self, name: &str, width: u32, height: u32) {
        let picture = image::RgbaImage::from_pixel(width, height, image::Rgba([0, 0, 0, 255]));
        picture.save(self.folder().join(name)).unwrap();
    }
}

fn good(round: u32) -> Answer {
    Answer {
        round,
        answer: Verdict::Good,
        at: 1.0,
        notes: Vec::new(),
    }
}

#[test]
fn what_is_put_out_is_read_and_what_cannot_be_still_shows() {
    let repo = Repo::new("look-read");
    // Not written yet: nothing to look at.
    assert!(look::find(&repo.0).is_empty());
    let item = repo.look(
        r#"{"id":"P1-1","round":1,"title":"Icons","line":"Icons to see",
"pictures":[{"name":"Side","before":"b.png","after":"a.png","what":"New"}]}"#,
    );
    assert_eq!(item.look.as_ref().unwrap().pictures[0].what, "New");
    assert_eq!(
        (item.line(), item.small()),
        (
            "Icons to see".to_owned(),
            "1 picture, before and after".to_owned()
        )
    );
    for (bad, why) in [
        ("{", "look.json can't be read"),
        (
            r#"{"id":"P1-2","round":1,"title":"","pictures":[{"name":"","after":""}]}"#,
            "its id is P1-2, its folder P1-1",
        ),
        (
            r#"{"id":"P1-1","round":1,"title":"","pictures":[]}"#,
            "it has no pictures",
        ),
    ] {
        let item = repo.look(bad);
        assert!(item.look.as_ref().unwrap_err().contains(why), "{item:?}");
        assert!(!item.answered());
    }
}

#[test]
fn a_picture_missing_too_large_or_outside_its_folder_is_refused() {
    let repo = Repo::new("look-pictures");
    let folder = repo.folder();
    repo.picture("a.png", 40, 20);
    assert_eq!(
        look::picture(&folder, "a.png").unwrap().dimensions(),
        (40, 20)
    );
    let refused = |name: &str| look::picture(&folder, name).unwrap_err();
    assert_eq!(refused("gone.png"), "gone.png is missing");
    repo.picture("wide.png", 9000, 1);
    assert_eq!(refused("wide.png"), "wide.png is too large: 9000 × 1");
    let heavy = fs::File::create(folder.join("heavy.png")).unwrap();
    heavy.set_len(look::MOST_FILE + 1).unwrap();
    assert_eq!(refused("heavy.png"), "heavy.png is too large");
    fs::write(folder.join("text.png"), "text").unwrap();
    assert_eq!(
        refused("text.png"),
        "text.png is not a picture paddock can read"
    );
    // Outside, by a path or by a link, even where there is a picture.
    fs::copy(folder.join("a.png"), repo.0.join("a.png")).unwrap();
    let whole = repo.0.join("a.png").display().to_string();
    for name in ["../../../../a.png", "./a.png", "..", "", &whole] {
        assert!(refused(name).ends_with("is not the name of a file beside look.json"));
    }
    std::os::unix::fs::symlink(repo.0.join("a.png"), folder.join("link.png")).unwrap();
    assert_eq!(refused("link.png"), "link.png leads out of its folder");
}

#[test]
fn answered_it_waits_no_more_until_the_next_round() {
    let repo = Repo::new("look-rounds");
    repo.picture("a.png", 40, 20);
    let first = repo.round(1);
    assert!(!first.answered());
    look::give(&first, &good(1)).unwrap();
    assert!(repo.item().answered());
    let second = repo.round(2);
    assert!(!second.answered());
    assert_eq!(second.line(), "Changed as you asked. Look again?");
    // What was looked at is no longer what is there: no answer to that is written.
    assert!(look::give(&first, &good(1)).is_err());
    assert_eq!(repo.item(), second);
}

#[test]
fn the_controller_is_told_in_these_words() {
    let folder = Path::new("/r/.git/paddock/look/P1-1");
    assert_eq!(
        look::words("P1-1", &good(1), folder),
        "P1-1 看过图，可以：照你的规矩合并、收尾。— paddock look"
    );
    let ring = Some(Ring {
        x: 0.0,
        y: 0.0,
        w: 0.5,
        h: 0.5,
    });
    let note = |picture: Option<&str>, ring, text: &str| Note {
        picture: picture.map(str::to_owned),
        ring,
        text: text.into(),
    };
    let back = |notes| Answer {
        answer: Verdict::Back,
        notes,
        ..good(2)
    };
    let notes = vec![
        note(Some("Side"), ring, "The bell is\ntoo small"),
        note(Some("Kanban"), ring, "Too dark"),
    ];
    assert_eq!(
        look::words("P1-1", &back(notes), folder),
        "P1-1 看过图，要改（第 2 轮）：1. Side：The bell is too small；2. Kanban：Too dark。\
圈好的图在 /r/.git/paddock/look/P1-1。— paddock look"
    );
    assert_eq!(
        look::words("P1-1", &back(vec![note(None, None, "All too big")]), folder),
        "P1-1 看过图，要改（第 2 轮）：1. All too big。— paddock look"
    );
}

#[test]
fn a_busy_controller_is_told_later_and_only_once() {
    let repo = Repo::new("look-sends");
    let item = repo.round(1);
    let kept = repo.0.join("state/look-sends.json");
    let (now, retry) = (Instant::now(), Duration::from_secs(30));
    let to = |_: &Path| Some("p/main".to_owned());
    let mut sends = Sends::load(Some(kept.clone()));
    sends.add(&item, 1, "words".into());
    // Nobody, or more than one, to tell.
    assert!(sends.next(now, |_| None).is_none());
    let (send, name) = sends.next(now, to).unwrap();
    assert_eq!((send.words.as_str(), name.as_str()), ("words", "p/main"));
    // On its way it does not go twice.
    assert!(sends.next(now, to).is_none());
    sends.went(&item.folder, Delivery::Later("busy".into()), now, retry);
    assert!(sends.next(now + retry / 2, to).is_none());
    // Kept across a restart, and tried again.
    let mut sends = Sends::load(Some(kept.clone()));
    assert!(sends.next(now, to).is_some());
    // Closed while it was on its way: nobody knows, so only the user has it sent again.
    let mut again = Sends::load(Some(kept.clone()));
    assert!(matches!(again.all()[0].going, Going::Failed(_)));
    assert!(again.next(now, to).is_none());
    again.retry(&item.folder);
    assert!(again.next(now, to).is_some());
    again.went(&item.folder, Delivery::Taken { merged: false }, now, retry);
    assert!(again.next(now + retry, to).is_none());
    assert!(Sends::load(Some(kept)).all().is_empty());
}
