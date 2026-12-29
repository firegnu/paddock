//! The pictures a controller puts out for the user to look at before a change to the interface is
//! merged (DESIGN §13 P5-221), worked out apart from the window so it can be tested: where they
//! lie, what is read and what is refused, the user's answer written beside them, the words that go
//! to the controller, and those words kept until it has them. `look_view.rs` draws the pictures;
//! `window_look.rs` looks for them, opens them and sends the words.
use crate::{kanban_loop::Delivery, layout_state};
use image::{ImageFormat, ImageReader, RgbaImage};
use resvg::{tiny_skia, usvg};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fmt::Write as _,
    io::Cursor,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant, UNIX_EPOCH},
};

/// Where the tasks to look at are, in the directory every worktree of the repository shares.
const PLACE: &str = "paddock/look";
const LOOK: &str = "look.json";
const ANSWER: &str = "answer.json";
/// The most read of either file.
const MOST_TEXT: u64 = 1 << 20;
/// The most of a picture: its file, each of its sides, and all of it in pixels.
pub const MOST_FILE: u64 = 30_000_000;
const MOST_SIDE: u32 = 8192;
const MOST_PIXELS: u64 = 40_000_000;
/// How wide a picture is about shown, in points; the rings on the ones sent back keep to it.
const SHOWN: f32 = 516.0;
/// The rings' colour, and the numbers' on it.
pub const RING: u32 = 0xf0a35e;
pub const ON_RING: u32 = 0x23160a;
/// What the words to the controller end with.
const SIGNED: &str = "— paddock look";

/// What is there to look at, as the controller wrote it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Look {
    pub id: String,
    pub round: u32,
    pub title: String,
    #[serde(default)]
    pub line: String,
    pub pictures: Vec<Picture>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Picture {
    pub name: String,
    #[serde(default)]
    pub before: Option<String>,
    pub after: String,
    #[serde(default)]
    pub what: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Good,
    Back,
}

/// A place on a picture, in shares of its width and height.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ring {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// What the user says is wrong: where, by the picture's name, or of the whole when nowhere.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub picture: Option<String>,
    pub ring: Option<Ring>,
    pub text: String,
}

/// The user's answer to one round.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub round: u32,
    pub answer: Verdict,
    pub at: f64,
    #[serde(default)]
    pub notes: Vec<Note>,
}

/// A task with pictures, answered or not.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Its repository's main worktree.
    pub repo: PathBuf,
    /// Where its pictures are, which tells it from the others.
    pub folder: PathBuf,
    pub id: String,
    /// When it was put out, in seconds.
    pub since: f64,
    /// What there is to look at, or why it cannot be read.
    pub look: Result<Look, String>,
    /// The last answer given: this round's, or the round's before.
    pub answer: Option<Answer>,
}

impl Item {
    pub fn round(&self) -> Option<u32> {
        self.look.as_ref().ok().map(|look| look.round)
    }

    /// The user has answered this round.
    pub fn answered(&self) -> bool {
        let answer = self.answer.as_ref().map(|answer| answer.round);
        answer.is_some() && answer == self.round()
    }

    pub fn title(&self) -> &str {
        self.look.as_ref().map_or(&self.id, |look| &look.title)
    }

    /// What its row says.
    pub fn line(&self) -> String {
        match &self.look {
            Ok(look) if !look.line.trim().is_empty() => plain(&look.line),
            Ok(look) if look.round > 1 => "Changed as you asked. Look again?".into(),
            Ok(look) => format!("{} is ready for you to look at", plain(&look.title)),
            Err(_) => "Its pictures can't be shown".into(),
        }
    }

    /// The smaller words under it.
    pub fn small(&self) -> String {
        let look = match &self.look {
            Ok(look) => look,
            Err(why) => return why.clone(),
        };
        let count = match look.pictures.len() {
            1 => "1 picture".to_owned(),
            count => format!("{count} pictures"),
        };
        if look.pictures.iter().any(|picture| picture.before.is_some()) {
            format!("{count}, before and after")
        } else {
            count
        }
    }
}

/// `text` in one line, its line breaks and the like as spaces.
fn plain(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The directory the worktrees of the repository at `repo`, its main worktree, share.
fn common(repo: &Path) -> Option<PathBuf> {
    let git = repo.join(".git");
    if git.is_dir() {
        return Some(git);
    }
    let text = std::fs::read_to_string(git).ok()?;
    let own = repo.join(text.strip_prefix("gitdir:")?.trim());
    let shared = std::fs::read_to_string(own.join("commondir"));
    Some(shared.map_or(own.clone(), |shared| own.join(shared.trim())))
}

/// The tasks of the repository at `repo` with a `look.json`, by id. It opens no picture, but blocks
/// all the same: off the UI thread.
pub fn find(repo: &Path) -> Vec<Item> {
    let Some(place) = common(repo).map(|common| common.join(PLACE)) else {
        return Vec::new();
    };
    let entries = std::fs::read_dir(place).into_iter().flatten().flatten();
    let mut items: Vec<Item> = entries
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| read(repo, entry.path()))
        .collect();
    items.sort_by(|a, b| a.id.cmp(&b.id));
    items
}

/// The task in `folder`; none while its `look.json` is not written yet.
fn read(repo: &Path, folder: PathBuf) -> Option<Item> {
    let id = folder.file_name()?.to_string_lossy().into_owned();
    let written = std::fs::symlink_metadata(folder.join(LOOK)).ok()?;
    let since = written.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let look = text_file::<Look>(&folder, LOOK).and_then(|look| sound(look, &id));
    Some(Item {
        repo: repo.to_owned(),
        look,
        answer: text_file(&folder, ANSWER).ok(),
        id,
        since: since.as_secs_f64(),
        folder,
    })
}

fn text_file<T: DeserializeOwned>(folder: &Path, name: &str) -> Result<T, String> {
    let bytes = own_file(folder, name, MOST_TEXT)?;
    serde_json::from_slice(&bytes).map_err(|error| format!("{name} can't be read: {error}"))
}

fn sound(look: Look, folder: &str) -> Result<Look, String> {
    let wrong = if look.id != folder {
        format!("its id is {}, its folder {folder}", plain(&look.id))
    } else if look.round == 0 {
        "rounds count from 1".into()
    } else if look.pictures.is_empty() {
        "it has no pictures".into()
    } else {
        return Ok(look);
    };
    Err(format!("{LOOK} can't be read: {wrong}"))
}

/// The bytes of `name`, which must be a file of `folder` itself: a path, or a link that leads out
/// of it, is not followed.
fn own_file(folder: &Path, name: &str, most: u64) -> Result<Vec<u8>, String> {
    let mut parts = Path::new(name).components();
    let one = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    );
    if !one || name.contains('/') {
        return Err(format!(
            "{} is not the name of a file beside {LOOK}",
            plain(name)
        ));
    }
    let missing = |_| format!("{name} is missing");
    let file = folder.join(name).canonicalize().map_err(missing)?;
    if file.parent() != folder.canonicalize().ok().as_deref() {
        return Err(format!("{name} leads out of its folder"));
    }
    let about = file.metadata().map_err(missing)?;
    if !about.is_file() {
        return Err(format!("{name} is not a file"));
    }
    if about.len() > most {
        return Err(format!("{name} is too large"));
    }
    std::fs::read(file).map_err(|error| format!("{name} can't be read: {error}"))
}

/// The picture `name` in `folder`, or why it cannot be shown. Blocks: off the UI thread.
pub fn picture(folder: &Path, name: &str) -> Result<RgbaImage, String> {
    let bytes = own_file(folder, name, MOST_FILE)?;
    let open = || ImageReader::with_format(Cursor::new(&bytes), ImageFormat::Png);
    let bad = |_| format!("{name} is not a picture paddock can read");
    let (width, height) = open().into_dimensions().map_err(bad)?;
    let pixels = u64::from(width) * u64::from(height);
    if width.max(height) > MOST_SIDE || pixels > MOST_PIXELS {
        return Err(format!("{name} is too large: {width} × {height}"));
    }
    Ok(open().decode().map_err(bad)?.into_rgba8())
}

/// What the controller is told of `answer`; `folder` has the pictures with the rings.
pub fn words(id: &str, answer: &Answer, folder: &Path) -> String {
    if answer.answer == Verdict::Good {
        return format!("{id} 看过图，可以：照你的规矩合并、收尾。{SIGNED}");
    }
    let notes: Vec<String> = answer
        .notes
        .iter()
        .enumerate()
        .map(|(at, note)| {
            let text = match plain(&note.text) {
                text if text.is_empty() => "（只画了圈）".into(),
                text => text,
            };
            match &note.picture {
                Some(picture) => format!("{}. {}：{text}", at + 1, plain(picture)),
                None => format!("{}. {text}", at + 1),
            }
        })
        .collect();
    let mut words = format!(
        "{id} 看过图，要改（第 {} 轮）：{}。",
        answer.round,
        notes.join("；")
    );
    if answer.notes.iter().any(|note| note.ring.is_some()) {
        let _ = write!(words, "圈好的图在 {}。", folder.display());
    }
    words + SIGNED
}

/// Writes the user's `answer` to `item`: the pictures with their rings, then `answer.json`. Not
/// when `look.json` is no longer what the user looked at. Blocks: off the UI thread.
pub fn give(item: &Item, answer: &Answer) -> Result<(), String> {
    let look = item.look.as_ref().map_err(String::clone)?;
    if read(&item.repo, item.folder.clone()).is_none_or(|now| now.look != item.look) {
        return Err("The pictures have changed. Close this and look again.".into());
    }
    for (at, picture) in look.pictures.iter().enumerate() {
        let rings: Vec<(usize, Ring)> = answer
            .notes
            .iter()
            .enumerate()
            .filter(|(_, note)| note.picture.as_ref() == Some(&picture.name))
            .filter_map(|(at, note)| Some((at + 1, note.ring?)))
            .collect();
        if !rings.is_empty() {
            let drawn = with_rings(self::picture(&item.folder, &picture.after)?, &rings)?;
            let name = format!("back-{}-{}.png", look.round, at + 1);
            put(&item.folder, &name, &drawn)?;
        }
    }
    let text = serde_json::to_vec_pretty(answer).map_err(|error| error.to_string())?;
    put(&item.folder, ANSWER, &text)
}

/// Written whole beside its place, then put there.
fn put(folder: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let saving = folder.join(format!("{name}.saving"));
    std::fs::write(&saving, bytes)
        .and_then(|()| std::fs::rename(&saving, folder.join(name)))
        .map_err(|error| format!("Couldn't write {name}: {error}"))
}

/// `picture` with the numbered rings drawn on it, as a PNG.
fn with_rings(mut picture: RgbaImage, rings: &[(usize, Ring)]) -> Result<Vec<u8>, String> {
    let (width, height) = picture.dimensions();
    let bad = || "Couldn't draw the rings".to_owned();
    // As large on it as in the window.
    let point = (width as f32 / SHOWN).max(1.0);
    let mut svg =
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">"#);
    for (number, ring) in rings {
        let (rx, ry) = (ring.w * width as f32 / 2.0, ring.h * height as f32 / 2.0);
        let (x, y) = (ring.x * width as f32, ring.y * height as f32);
        for (color, thick) in [("#000000", 4.5), ("#f0a35e", 2.5)] {
            let _ = write!(
                svg,
                r#"<ellipse cx="{}" cy="{}" rx="{rx}" ry="{ry}" fill="none" stroke="{color}" stroke-width="{}"/>"#,
                x + rx,
                y + ry,
                thick * point,
            );
        }
        // The number's disc on the ring's upper left, kept on the picture.
        let r = 9.5 * point;
        let cx = (x + 0.5 * point).clamp(r, (width as f32 - r).max(r));
        let cy = (y + 2.5 * point).clamp(r, (height as f32 - r).max(r));
        let digits = number.to_string();
        let step = 6.0;
        let left = -step * (digits.len() as f32 - 1.0) / 2.0;
        let _ = write!(
            svg,
            r##"<g transform="translate({cx} {cy}) scale({point})"><circle r="9.5" fill="#f0a35e"/><g fill="none" stroke="#23160a" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">"##
        );
        for (at, digit) in digits.bytes().enumerate() {
            let at = left + step * at as f32;
            let path = DIGITS[usize::from(digit - b'0')];
            let _ = write!(svg, r#"<path transform="translate({at} 0)" d="{path}"/>"#);
        }
        svg.push_str("</g></g>");
    }
    svg.push_str("</svg>");
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).map_err(|_| bad())?;
    let mut over = tiny_skia::Pixmap::new(width, height).ok_or_else(bad)?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut over.as_mut());
    for (pixel, over) in picture.pixels_mut().zip(over.pixels()) {
        let left = 255 - u32::from(over.alpha());
        let on = |under: u8, over: u8| (u32::from(over) + u32::from(under) * left / 255) as u8;
        let [r, g, b, a] = pixel.0;
        pixel.0 = [
            on(r, over.red()),
            on(g, over.green()),
            on(b, over.blue()),
            on(a, over.alpha()),
        ];
    }
    let mut bytes = Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, ImageFormat::Png)
        .map_err(|_| bad())?;
    Ok(bytes.into_inner())
}

/// The digits as strokes about the middle, 8 points tall: resvg draws no text here.
const DIGITS: [&str; 10] = [
    "M0-4C3-4 3 4 0 4C-3 4-3-4 0-4Z",
    "M-1.6-2.6L.4-4V4",
    "M-2-2.2C-2-4.6 2.2-4.6 2.2-2C2.2 0-1 1.8-2.2 4H2.4",
    "M-2-3.2C-.4-4.8 2.2-4 2-1.9C1.8-.5.6-.2-.4-.2C.8-.2 2.4.2 2.3 1.9C2.2 4.4-1 4.6-2.3 3",
    "M1 4V-4L-2.6 1.8H2.6",
    "M2-4H-1.6L-2-.4C0-1.4 2.4-.6 2.3 1.6C2.2 4.4-1 4.6-2.3 3",
    "M1.6-4C-1-2.8-2.3-.6-2.3 1.5C-2.3 4.8 2.3 4.8 2.3 1.5C2.3-1.4-1.6-1.4-2.2 1",
    "M-2.3-4H2.3L-.8 4",
    "M0-.3C-2.6-.8-2.4-4 0-4C2.4-4 2.6-.8 0-.3C-3.2.2-3 4 0 4C3 4 3.2.2 0-.3Z",
    "M-1.6 4C1 2.8 2.3.6 2.3-1.5C2.3-4.8-2.3-4.8-2.3-1.5C-2.3 1.4 1.6 1.4 2.2-1",
];

/// How far words on their way are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Going {
    Waiting,
    /// Being handed over: found so on starting, nobody can tell whether they arrived.
    Trying,
    /// Only the user tries again.
    Failed(String),
}

/// Words for a repository's controller that it does not have yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Send {
    pub repo: PathBuf,
    pub folder: PathBuf,
    pub round: u32,
    pub words: String,
    pub going: Going,
    /// Not before then: the controller was busy.
    #[serde(skip)]
    after: Option<Instant>,
    /// It was turned away once: it waits while it is tried again, too.
    #[serde(skip)]
    late: bool,
}

impl Send {
    /// It could not go at once, and goes by itself.
    pub fn queued(&self) -> bool {
        self.going == Going::Waiting || (self.going == Going::Trying && self.late)
    }
}

/// Where they are kept, beside the layout: `$XDG_STATE_HOME/paddock/look-sends.json`.
pub fn kept_path() -> Option<PathBuf> {
    layout_state::default_path().map(|path| path.with_file_name("look-sends.json"))
}

/// The words on their way to controllers, kept across restarts. Each arrives once: it is written
/// down that they are being handed over before they are.
pub struct Sends {
    path: Option<PathBuf>,
    all: Vec<Send>,
}

impl Sends {
    /// As kept at `path`; `None` keeps them only in memory. A file that cannot be read gives none.
    pub fn load(path: Option<PathBuf>) -> Self {
        let bytes = path.as_ref().and_then(|path| std::fs::read(path).ok());
        let mut all: Vec<Send> = bytes
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        for send in &mut all {
            if send.going == Going::Trying {
                let why = "paddock closed while telling the controller, which may know already";
                send.going = Going::Failed(why.into());
            }
        }
        Sends { path, all }
    }

    pub fn all(&self) -> &[Send] {
        &self.all
    }

    pub fn of(&self, folder: &Path) -> Option<&Send> {
        self.all.iter().find(|send| send.folder == folder)
    }

    /// `words` about `item` are to go, in place of any about it that have not.
    pub fn add(&mut self, item: &Item, round: u32, words: String) {
        self.all.retain(|send| send.folder != item.folder);
        self.all.push(Send {
            repo: item.repo.clone(),
            folder: item.folder.clone(),
            round,
            words,
            going: Going::Waiting,
            after: None,
            late: false,
        });
        // Not kept, they still go while paddock runs.
        let _ = self.save();
    }

    /// Lets go of those about pictures that are gone or are another round's by now, as `found` has
    /// `repo`'s.
    pub fn keep(&mut self, repo: &Path, found: &[Item]) {
        let before = self.all.len();
        self.all.retain(|send| {
            send.repo != repo
                || send.going == Going::Trying
                || found.iter().any(|item| {
                    item.folder == send.folder
                        && item.round().is_none_or(|round| round == send.round)
                })
        });
        if self.all.len() != before {
            let _ = self.save();
        }
    }

    /// The words to hand over now, and to whom: `to` names a repository's only controller. They
    /// count as being handed over, which must be on disk first; otherwise they fail.
    pub fn next(
        &mut self,
        now: Instant,
        to: impl Fn(&Path) -> Option<String>,
    ) -> Option<(Send, String)> {
        let at = self.all.iter().position(|send| {
            send.going == Going::Waiting
                && send.after.is_none_or(|after| after <= now)
                && to(&send.repo).is_some()
        })?;
        let to = to(&self.all[at].repo)?;
        self.all[at].going = Going::Trying;
        if let Err(error) = self.save() {
            self.all[at].going = Going::Failed(format!("Couldn't save the answer: {error}"));
            return None;
        }
        Some((self.all[at].clone(), to))
    }

    /// How handing over the words about `folder` went.
    pub fn went(&mut self, folder: &Path, delivery: Delivery, now: Instant, retry: Duration) {
        let Some(at) = self.all.iter().position(|send| send.folder == folder) else {
            return;
        };
        match delivery {
            Delivery::Taken { .. } => {
                self.all.remove(at);
            }
            Delivery::Later(_) => {
                self.all[at].going = Going::Waiting;
                self.all[at].after = Some(now + retry);
                self.all[at].late = true;
            }
            Delivery::Failed(why) => self.all[at].going = Going::Failed(why),
        }
        let _ = self.save();
    }

    /// The user has it tried again, at once.
    pub fn retry(&mut self, folder: &Path) {
        let Some(send) = self.all.iter_mut().find(|send| send.folder == folder) else {
            return;
        };
        if send.going != Going::Trying {
            send.going = Going::Waiting;
            send.after = None;
            let _ = self.save();
        }
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let saving = path.with_extension("json.saving");
        std::fs::write(&saving, serde_json::to_vec_pretty(&self.all)?)?;
        std::fs::rename(&saving, path)
    }
}
