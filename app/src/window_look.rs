//! The window's part in looking at pictures (DESIGN §13 P5-221): it looks for them in the
//! repositories of this Mac's agents, opens them, has the user's answer written and hands the
//! words to the repository's controller, now or once it can take them. The rules are `look.rs`'s,
//! the drawing `look_view.rs`'s.
use super::*;
use crate::{
    corral::Client,
    kanban, kanban_loop, kanban_repos,
    look::{self, Answer, Going, Item, Send, Sends, Verdict},
    look_view::{Draft as LookDraft, LookEvent},
    overview::Pictures,
};
use std::{collections::BTreeSet, path::Path, sync::atomic::AtomicBool};

/// How often the repositories are looked through.
const EVERY: Duration = Duration::from_secs(3);

/// What there is to look at, and what the user has made of it.
pub(super) struct Looks {
    items: Vec<Item>,
    /// What was ringed and written and not sent, by folder and round.
    drafts: HashMap<(PathBuf, u32), LookDraft>,
    sends: Sends,
    /// Why the controller does not have an answer, by folder, where the user has to know.
    stuck: HashMap<PathBuf, String>,
    /// How long to a next try with a controller that is busy, which a test makes short.
    retry: Duration,
    sending: bool,
    /// Counts the answers, so that a look through begun before one is not taken after it.
    answers: u64,
    _watch: Task<()>,
}

impl Looks {
    pub(super) fn new(cx: &mut Context<PaddockWindow>) -> Self {
        let watch = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                let Ok(found) = this.update(cx, |this, cx| this.look_through(cx)) else {
                    return;
                };
                found.await;
            }
        });
        Looks {
            items: Vec::new(),
            drafts: HashMap::new(),
            sends: Sends::load(look::kept_path()),
            stuck: HashMap::new(),
            retry: Duration::from_secs_f64(kanban_loop::RETRY),
            sending: false,
            answers: 0,
            _watch: watch,
        }
    }

    /// Those waiting for the user: to be looked at, or for the controller to be told.
    fn waiting(&self) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .filter(|item| !item.answered() || self.stuck.contains_key(&item.folder))
    }

    /// The repository and task of each answer its controller could not take yet, which goes by
    /// itself: nothing for the user to do (P5-249).
    pub(super) fn queued(&self) -> Vec<(PathBuf, String)> {
        let queued = |item: &&Item| {
            item.answered()
                && !self.stuck.contains_key(&item.folder)
                && self.sends.of(&item.folder).is_some_and(Send::queued)
        };
        let items = self.items.iter().filter(queued);
        items
            .map(|item| (item.repo.clone(), item.id.clone()))
            .collect()
    }

    /// The same for the Overview and the menu bar.
    pub(super) fn pictures(&self) -> Vec<Pictures> {
        self.waiting()
            .map(|item| {
                let stuck = self.stuck.get(&item.folder);
                Pictures {
                    folder: item.folder.clone(),
                    label: format!("{} in {}", item.id, kanban_repos::name(&item.repo)),
                    since: match (stuck, &item.answer) {
                        (Some(_), Some(answer)) => answer.at,
                        _ => item.since,
                    },
                    line: match stuck {
                        Some(_) => "The controller doesn't have your answer yet".into(),
                        None => item.line(),
                    },
                    small: stuck.cloned().unwrap_or_else(|| item.small()),
                }
            })
            .collect()
    }

    /// The same for the board: the repository, the task and the folder.
    pub(super) fn ids(&self) -> Vec<(PathBuf, String, PathBuf)> {
        self.waiting()
            .map(|item| (item.repo.clone(), item.id.clone(), item.folder.clone()))
            .collect()
    }
}

impl PaddockWindow {
    /// Looks through the repositories with an agent of this Mac's, and those whose controller is
    /// still to be told something; off the UI thread.
    fn look_through(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let panel = self.local_sidebar().read(cx).panel();
        let theirs = panel.agents.iter().filter_map(|a| panel.repository(a));
        let told = self.looks.sends.all().iter().map(|send| &*send.repo);
        let repos: BTreeSet<PathBuf> = theirs.chain(told).map(Path::to_owned).collect();
        let answers = self.looks.answers;
        let found = cx.background_spawn(async move {
            let find = |repo: PathBuf| (look::find(&repo), repo);
            repos.into_iter().map(find).collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                if this.looks.answers == answers {
                    this.found(found, cx);
                }
            });
        })
    }

    fn found(&mut self, found: Vec<(Vec<Item>, PathBuf)>, cx: &mut Context<Self>) {
        let before = self.looks.pictures();
        for (items, repo) in &found {
            // A repository that is not there just now, on a disk taken out, says nothing.
            if repo.exists() {
                self.looks.sends.keep(repo, items);
            }
        }
        self.looks.items = found.into_iter().flat_map(|(items, _)| items).collect();
        let items = &self.looks.items;
        self.looks.drafts.retain(|(folder, round), _| {
            items
                .iter()
                .any(|item| item.folder == *folder && item.round() == Some(*round))
        });
        self.tell_controllers(cx);
        self.settle_look(cx);
        if self.looks.pictures() != before {
            self.tell_menubar(cx);
            cx.notify();
        }
    }

    /// Hands the next words over to a repository's only controller, as the Kanban Loop does: never
    /// forced, and later when it is busy. One at a time.
    fn tell_controllers(&mut self, cx: &mut Context<Self>) {
        let sidebar = self.local_sidebar().read(cx);
        // Before corral has told of the agents, and while it cannot, nobody is missing.
        let known = sidebar.listed_at().is_some() && sidebar.read_error().is_none();
        let agents = if known && !self.looks.sends.all().is_empty() {
            sidebar.seen()
        } else {
            Vec::new()
        };
        let looks = &mut self.looks;
        looks.stuck.clear();
        for send in looks.sends.all() {
            let why = match (
                &send.going,
                kanban::controllers_for(&send.repo, &agents).len(),
            ) {
                (Going::Failed(why), _) => why.clone(),
                (Going::Waiting, 0) if known => "The repository has no controller".into(),
                (Going::Waiting, 2..) => "The repository has more than one controller".into(),
                _ => continue,
            };
            looks.stuck.insert(send.folder.clone(), why);
        }
        if !known || looks.sending {
            return;
        }
        let only = |repo: &Path| match kanban::controllers_for(repo, &agents)[..] {
            [only] => Some(only.name.clone()),
            _ => None,
        };
        let Some((send, to)) = looks.sends.next(Instant::now(), only) else {
            return;
        };
        looks.sending = true;
        let client = Client::local(self.template.corral.clone());
        let words = send.words;
        let handed = cx.background_spawn(async move {
            kanban_loop::deliver(&client, &to, &words, &AtomicBool::new(false))
        });
        cx.spawn(async move |this, cx| {
            let delivery = handed.await;
            let _ = this.update(cx, |this, cx| {
                let retry = this.looks.retry;
                this.looks.sending = false;
                this.looks
                    .sends
                    .went(&send.folder, delivery, Instant::now(), retry);
                this.tell_controllers(cx);
                this.settle_look(cx);
                this.tell_menubar(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Shuts the open pictures once the controller has the answer to them, or cannot be told, which
    /// their row then says; until then they say that it waits (P5-249).
    fn settle_look(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.look.as_ref().filter(|view| view.read(cx).given()) else {
            return;
        };
        let folder = &view.read(cx).item().folder;
        let stuck = self.looks.stuck.contains_key(folder);
        match self.looks.sends.of(folder).filter(|_| !stuck) {
            None => view.update(cx, |_, cx| cx.emit(LookEvent::Close)),
            Some(send) if send.queued() => view.update(cx, |view, cx| view.queue(cx)),
            Some(_) => {}
        }
    }

    /// How many tasks wait for the user to look at their pictures.
    pub fn looks_waiting(&self) -> usize {
        self.looks.waiting().count()
    }

    /// The pictures in `folder` over the dimmed window, with what was ringed and written before.
    pub fn open_look(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let mut items = self.looks.items.iter();
        let Some(item) = items.find(|item| item.folder == folder).cloned() else {
            return;
        };
        let draft = item
            .round()
            .and_then(|round| self.looks.drafts.get(&(folder.to_owned(), round)))
            .cloned()
            .unwrap_or_default();
        let place = kanban_repos::name(&item.repo);
        let (stuck, theme) = (self.looks.stuck.get(folder).cloned(), self.theme.clone());
        let view = cx.new(|cx| LookView::new(item, place, draft, stuck, theme, cx));
        cx.subscribe_in(&view, window, Self::on_look).detach();
        self.let_go(Some(Popup::Look));
        self.palette = None;
        self.chooser = Chooser::default();
        window.focus(&view.focus_handle(cx), cx);
        self.look = Some(view);
        self.popup = Some(Popup::Look);
        cx.notify();
    }

    fn on_look(
        &mut self,
        view: &Entity<LookView>,
        event: &LookEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let item = view.read(cx).item().clone();
        match event {
            LookEvent::Close => self.close_popup(window, cx),
            LookEvent::Changed => {
                if let Some(round) = item.round() {
                    let draft = view.read(cx).draft(cx);
                    self.looks.drafts.insert((item.folder, round), draft);
                }
            }
            LookEvent::Retry => {
                self.looks.sends.retry(&item.folder);
                self.tell_controllers(cx);
                self.tell_menubar(cx);
                self.close_popup(window, cx);
            }
            LookEvent::Good | LookEvent::Back(_) => {
                let (verdict, notes) = match event {
                    LookEvent::Back(notes) => (Verdict::Back, notes.clone()),
                    _ => (Verdict::Good, Vec::new()),
                };
                let Some(round) = item.round() else { return };
                let answer = Answer {
                    round,
                    answer: verdict,
                    at: now(),
                    notes,
                };
                self.answer_look(view.clone(), item, answer, window, cx);
            }
        }
    }

    /// Has `answer` written beside the pictures, then sent.
    fn answer_look(
        &mut self,
        view: Entity<LookView>,
        item: Item,
        answer: Answer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let written = cx.background_spawn({
            let (item, answer) = (item.clone(), answer.clone());
            async move { look::give(&item, &answer) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let written = written.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Err(why) = written {
                    return view.update(cx, |view, cx| view.refuse(why, cx));
                }
                let words = look::words(&item.id, &answer, &item.folder);
                this.looks.answers += 1;
                this.looks.sends.add(&item, answer.round, words);
                let key = (item.folder.clone(), answer.round);
                this.looks.drafts.remove(&key);
                let mut items = this.looks.items.iter_mut();
                if let Some(own) = items.find(|own| own.folder == item.folder) {
                    own.answer = Some(answer);
                }
                view.update(cx, |view, cx| view.give(window, cx));
                this.tell_controllers(cx);
                this.settle_look(cx);
                this.tell_menubar(cx);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, VisualTestContext};
    use std::fs;

    const CORRAL: &str = r#"#!/bin/sh
dir=$(dirname "$0")
case "$1" in
ls) echo "{\"ok\":true,\"agents\":[{\"name\":\"p/main\",\"cwd\":\"$dir/p\",\"instance\":\"i\"}]}" ;;
status) echo '{"ok":true,"kind":"claude","state":"idle","labels":{"role":"controller"}}' ;;
send) if [ -e "$dir/busy" ]; then echo x >> "$dir/turned-away"; echo '{"ok":false,"error":"not_idle","message":"busy"}'; exit 7
  else echo "$2 $3" >> "$dir/sent"; echo '{"ok":true}'; fi ;;
*) echo '{"ok":false,"error":"no"}'; exit 1 ;;
esac
"#;

    fn put_out(folder: &Path, round: u32) {
        let text = format!(
            r#"{{"id":"P1-1","round":{round},"title":"New icons","pictures":[
{{"name":"Sidebar","before":"a.png","after":"b.png"}},{{"name":"Kanban","after":"b.png"}}]}}"#
        );
        fs::write(folder.join("new"), text).unwrap();
        fs::rename(folder.join("new"), folder.join("look.json")).unwrap();
    }

    /// Lets the window and what runs beside it go on until `done`.
    fn until(
        root: &Entity<PaddockWindow>,
        cx: &mut VisualTestContext,
        what: &str,
        mut done: impl FnMut(&PaddockWindow, &gpui::App) -> bool,
    ) {
        let began = Instant::now();
        while !root.read_with(cx, |root, cx| done(root, cx)) {
            assert!(began.elapsed() < Duration::from_secs(20), "never {what}");
            std::thread::sleep(Duration::from_millis(10));
            cx.executor().advance_clock(Duration::from_millis(500));
            cx.run_until_parked();
        }
    }

    fn click(cx: &mut VisualTestContext, button: &'static str) {
        let at = cx.debug_bounds(button).expect(button).center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    }

    /// The whole way with a corral and pictures of its own (P5-221): they show up, are ringed and
    /// sent back, wait for a controller that is busy, come again changed and are approved. In a
    /// child process, for a home of its own.
    #[gpui::test]
    fn pictures_are_sent_back_then_approved(cx: &mut gpui::TestAppContext) {
        const CHILD: &str = "PADDOCK_LOOK_TEST";
        if std::env::var_os(CHILD).is_none() {
            use std::os::unix::fs::PermissionsExt;
            let dir = std::env::temp_dir().join(format!("paddock-look-{}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            let dir = dir.canonicalize().unwrap();
            let git = std::process::Command::new("git")
                .args(["init", "-q", "-b", "main", "p"])
                .current_dir(&dir)
                .status();
            assert!(git.unwrap().success());
            let corral = dir.join("corral");
            fs::write(&corral, CORRAL).unwrap();
            fs::set_permissions(&corral, fs::Permissions::from_mode(0o755)).unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "window::look_part::tests::pictures_are_sent_back_then_approved",
                    "--nocapture",
                ])
                .env_remove("CORRAL_HOME")
                .env(CHILD, &dir)
                .env("HOME", &dir)
                .env("XDG_STATE_HOME", dir.join("state"))
                .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
                .current_dir(&dir)
                .output()
                .unwrap();
            fs::remove_dir_all(&dir).unwrap();
            assert!(
                result.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr),
            );
            return;
        }
        let dir = PathBuf::from(std::env::var_os(CHILD).unwrap());
        let folder = dir.join("p/.git/paddock/look/P1-1");
        fs::create_dir_all(&folder).unwrap();
        for name in ["a.png", "b.png"] {
            let picture = image::RgbaImage::from_pixel(600, 400, image::Rgba([90, 90, 90, 255]));
            picture.save(folder.join(name)).unwrap();
        }
        cx.update(|cx| {
            cx.bind_keys(menu::bindings());
            cx.bind_keys(crate::text_input::bindings());
        });
        let config = Config {
            mascot_enabled: false,
            ..Config::default()
        };
        let options = Options {
            corral: dir.join("corral").display().to_string(),
            ..crate::view::tests::shell_options()
        };
        let (root, cx) = cx.add_window_view(|window, cx| {
            let theme = Theme::from_config(&config).unwrap();
            let shell = NewShell {
                program: "/bin/cat".into(),
                cwd: "/".into(),
                instance: String::new(),
                ctl_problem: None,
            };
            let store = (Store::skip(None), None);
            PaddockWindow::new(&config, theme, options, shell, store, window, cx)
        });
        cx.simulate_resize(gpui::size(px(1200.0), px(800.0)));
        let open = |cx: &mut VisualTestContext| {
            root.update_in(cx, |root, window, cx| root.open_look(&folder, window, cx));
            cx.run_until_parked();
            let view = root.read_with(cx, |root, _| root.look.clone()).unwrap();
            until(&root, cx, "read", |_, cx| {
                view.read(cx).can_approve(cx) || view.read(cx).can_send_back(cx)
            });
            view
        };

        put_out(&folder, 1);
        until(&root, cx, "found", |root, _| !root.looks.ids().is_empty());
        root.read_with(cx, |root, cx| {
            let page = root.overview_page(cx);
            assert_eq!(page.sentence.pieces[1].0, " needs you.");
            assert_eq!(page.asks[0].label, "P1-1 in p");
            let panel = crate::menubar::Panel::of(&page);
            assert_eq!(
                panel.asks[0].question,
                "New icons is ready for you to look at"
            );
            assert_eq!(panel.asks[0].more, "2 pictures, before and after");
            assert_eq!(panel.ways()[0], crate::menubar::Go::Look(folder.clone()));
        });

        // A ring dragged on the later picture, and the words for it.
        let view = open(cx);
        let on = view.read_with(cx, |view, _| view.taking());
        let at = |x: f32, y: f32| {
            gpui::point(
                on.origin.x + on.size.width * x,
                on.origin.y + on.size.height * y,
            )
        };
        let (left, none) = (gpui::MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_down(at(0.25, 0.25), left, none);
        cx.simulate_mouse_move(at(0.5, 0.75), left, none);
        cx.simulate_mouse_up(at(0.5, 0.75), left, none);
        let answers = |cx: &mut VisualTestContext| {
            let view = root.read_with(cx, |root, _| root.look.clone()).unwrap();
            view.read_with(cx, |view, cx| {
                (view.can_send_back(cx), view.can_approve(cx))
            })
        };
        assert_eq!(answers(cx), (false, false));
        cx.simulate_input("The bell is too small");
        assert_eq!(answers(cx), (true, false));
        // With words `Looks good` does nothing.
        click(cx, "look-good");
        assert!(!folder.join("answer.json").exists());

        // Shut and opened again, it is all still there.
        cx.simulate_keystrokes("escape");
        assert_eq!(root.read_with(cx, |root, _| root.popup), None);
        assert_eq!(root.read_with(cx, |root, _| root.looks.ids().len()), 1);
        open(cx);
        assert_eq!(answers(cx), (true, false));

        // Sent back while the controller is busy, it goes later, by itself and once; the window
        // stays and says so (P5-249).
        fs::write(dir.join("busy"), "").unwrap();
        click(cx, "look-back");
        until(&root, cx, "turned away", |root, _| {
            dir.join("turned-away").exists() && !root.looks.sending
        });
        assert_eq!(root.read_with(cx, |root, _| root.popup), Some(Popup::Look));
        assert_eq!(answers(cx), (false, false));
        assert!(cx.debug_bounds("look-queued").is_some());
        root.read_with(cx, |root, _| {
            assert_eq!(root.looks.queued(), [(dir.join("p"), "P1-1".into())]);
            assert!(root.looks.ids().is_empty());
        });
        assert!(folder.join("back-1-1.png").exists());
        assert!(!dir.join("sent").exists());
        root.update(cx, |root, _| {
            root.looks.retry = Duration::from_millis(1);
            root.looks.sends.retry(&folder);
        });
        fs::remove_file(dir.join("busy")).unwrap();
        until(&root, cx, "sent", |root, _| {
            root.looks.sends.all().is_empty() && root.popup.is_none()
        });
        assert!(root.read_with(cx, |root, _| root.looks.queued().is_empty()));
        let back = format!(
            "p/main P1-1 看过图，要改（第 1 轮）：1. Sidebar：The bell is too small。圈好的图在 {}。— paddock look\n",
            folder.display()
        );
        assert_eq!(fs::read_to_string(dir.join("sent")).unwrap(), back);

        // Changed, it comes again; approved, it goes.
        put_out(&folder, 2);
        until(&root, cx, "found again", |root, _| {
            !root.looks.ids().is_empty()
        });
        let line = root.read_with(cx, |root, _| root.looks.pictures()[0].line.clone());
        assert_eq!(line, "Changed as you asked. Look again?");
        open(cx);
        assert_eq!(answers(cx), (false, true));
        // Shut while the answer waits, it still goes.
        fs::remove_file(dir.join("turned-away")).unwrap();
        fs::write(dir.join("busy"), "").unwrap();
        click(cx, "look-good");
        until(&root, cx, "turned away again", |root, _| {
            dir.join("turned-away").exists() && !root.looks.sending
        });
        cx.simulate_keystrokes("escape");
        root.read_with(cx, |root, _| {
            assert_eq!(root.popup, None);
            assert_eq!(root.looks.queued().len(), 1);
        });
        fs::remove_file(dir.join("busy")).unwrap();
        until(&root, cx, "told", |root, _| {
            root.popup.is_none() && root.looks.sends.all().is_empty()
        });
        assert!(root.read_with(cx, |root, _| root.looks.ids().is_empty()));
        let good = "p/main P1-1 看过图，可以：照你的规矩合并、收尾。— paddock look\n";
        let sent = back + good;
        assert_eq!(fs::read_to_string(dir.join("sent")).unwrap(), sent);

        // With the controller free the pictures shut by themselves.
        put_out(&folder, 3);
        until(&root, cx, "found once more", |root, _| {
            !root.looks.ids().is_empty()
        });
        open(cx);
        click(cx, "look-good");
        until(&root, cx, "told at once", |root, _| {
            root.popup.is_none() && root.looks.sends.all().is_empty()
        });
        assert_eq!(fs::read_to_string(dir.join("sent")).unwrap(), sent + good);
    }
}
