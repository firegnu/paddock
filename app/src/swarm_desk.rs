//! What the page of a swarm that writes keeps besides (DESIGN §13 P5-274b): the part whose row is
//! open, the limits as they are changed there until they are sent, what is typed about the plan,
//! and what was decided and is on its way to ranch. `swarm_build_draw.rs` draws it.
use super::*;
use crate::swarm_build;

/// What the box for another plan says while it is empty.
const DIFFERENT: &str = "What should be different?";

pub(super) struct Desk {
    /// The part whose row shows all there is of it.
    pub open: Option<usize>,
    /// How many agents and minutes the limits are set to here, until ranch has them.
    pub set: Option<(usize, u32)>,
    /// Whether the panel that changes them hangs open.
    pub limits: bool,
    /// Whether it is being typed what should be different about the plan, and what is.
    pub splitting: bool,
    pub words: Entity<TextInput>,
    /// What was decided and is on its way; what was last not taken, and why.
    pub sending: Option<Decision>,
    pub refused: Option<(Decision, String)>,
    /// The writer who is to be stopped, asked about once more.
    pub stopping: Option<String>,
    pub rows: ScrollHandle,
    /// Whether it is known who wrote when: then there is a timeline, and the board is another (P5-283).
    pub timed: bool,
    /// The message that stands out on both, by its number, and those opened to their last line.
    pub lit: Option<usize>,
    pub whole: HashSet<usize>,
    /// Where what opens that panel was drawn.
    pub pill: Rc<Cell<Bounds<Pixels>>>,
    _typing: Subscription,
}

impl Desk {
    pub(super) fn new(colors: text_input::Colors, cx: &mut Context<SwarmView>) -> Desk {
        let words = cx.new(|cx| {
            TextInput::new("", DIFFERENT, colors, cx)
                .wrapping(true)
                .sending()
        });
        let typing = cx.subscribe(&words, |this, _, _: &Changed, cx| {
            this.desk.refused = None;
            cx.notify();
        });
        Desk {
            open: None,
            set: None,
            limits: false,
            splitting: false,
            words,
            sending: None,
            refused: None,
            stopping: None,
            rows: ScrollHandle::new(),
            timed: false,
            lit: None,
            whole: HashSet::new(),
            pill: Rc::default(),
            _typing: typing,
        }
    }
}

impl SwarmView {
    /// Whether what its lead waits for is before the user's eyes, not behind another page.
    pub fn shows_ask(&self, cx: &gpui::App) -> bool {
        !self.narrow(cx) || self.page() == Page::Table
    }

    /// The limits as they are set here, else as ranch has them.
    pub(super) fn limits(&self, swarm: &Swarm) -> (usize, u32) {
        let own = (swarm.most, swarm.minutes as u32);
        self.desk.set.unwrap_or(own)
    }

    /// Which of them are others than ranch's.
    pub(super) fn reset(&self, swarm: &Swarm) -> swarm_build::Bounds {
        let (agents, minutes) = self.limits(swarm);
        swarm_build::Bounds {
            agents: (agents != swarm.most).then_some(agents),
            minutes: (minutes != swarm.minutes as u32).then_some(minutes),
        }
    }

    pub(super) fn set_limits(&mut self, to: (usize, u32), cx: &mut Context<Self>) {
        (self.desk.set, self.desk.refused) = (Some(to), None);
        cx.notify();
    }

    /// The panel with the limits, opened or closed: what was set in it and not sent is no more.
    pub(super) fn hang_limits(&mut self, open: bool, cx: &mut Context<Self>) {
        (self.desk.limits, self.desk.set, self.desk.refused) = (open, None, None);
        cx.notify();
    }

    /// Opens the row of the part `n`, or closes it.
    pub(super) fn unfold(&mut self, n: usize, cx: &mut Context<Self>) {
        self.desk.open = (self.desk.open != Some(n)).then_some(n);
        self.desk.stopping = None;
        cx.notify();
    }

    /// The message `n` stands out with its arrow, or none does.
    pub(super) fn light(&mut self, n: Option<usize>, cx: &mut Context<Self>) {
        self.desk.lit = n;
        cx.notify();
    }

    /// Shows all of the message `n` at the board's line `at`, or its beginning again.
    pub(super) fn open_words(&mut self, n: usize, at: usize, cx: &mut Context<Self>) {
        if !self.desk.whole.remove(&n) {
            self.desk.whole.insert(n);
        }
        // What is over it stays where it is, at the board's end too.
        self.list.pause_following_tail();
        self.list.remeasure_items(at..at + 1);
        cx.notify();
    }

    /// Asks once more about stopping `member`, or not any more.
    pub(super) fn ask_one(&mut self, member: Option<String>, cx: &mut Context<Self>) {
        (self.desk.stopping, self.desk.refused) = (member, None);
        cx.notify();
    }

    /// Where it is typed what should be different, or back from there.
    pub(super) fn split_anew(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        (self.desk.splitting, self.desk.refused) = (on, None);
        let keys = match on {
            true => self.desk.words.read(cx).focus_handle(cx),
            false => self.focus.clone(),
        };
        window.focus(&keys, cx);
        cx.notify();
    }

    /// What was typed about the plan `n`, on its way to the lead.
    pub(super) fn send_split(&mut self, n: usize, cx: &mut Context<Self>) {
        let words = self.desk.words.read(cx);
        let text = words.text().trim().to_owned();
        if !text.is_empty() && !words.composing() {
            self.decide(Decision::Reject(n, text), cx);
        }
    }

    pub(super) fn decide(&mut self, decision: Decision, cx: &mut Context<Self>) {
        if self.desk.sending.is_some() {
            return;
        }
        (self.desk.sending, self.desk.refused) = (Some(decision.clone()), None);
        cx.emit(SwarmEvent::Decide(decision));
        cx.notify();
    }

    /// What became of what was decided. Not taken, it stays as it was set, with the reason.
    pub fn decided(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        let Some(decision) = self.desk.sending.take() else {
            return;
        };
        match (result, &decision) {
            (Err(why), _) => self.desk.refused = Some((decision, why)),
            (Ok(()), Decision::Approve(..)) => self.desk.set = None,
            (Ok(()), Decision::Reject(..)) => self.leave_split(cx),
            (Ok(()), Decision::Limit(_)) => (self.desk.set, self.desk.limits) = (None, false),
            (Ok(()), Decision::StopOne(_)) => self.desk.stopping = None,
        }
        cx.notify();
    }

    fn leave_split(&mut self, cx: &mut Context<Self>) {
        self.desk.splitting = false;
        (self.desk.words).update(cx, |words, cx| words.set_text("", cx));
    }

    /// What was set and typed here was about what the lead waited for then: with something else
    /// to decide it is begun anew, and what was not taken of it says that it is another now.
    pub(super) fn ask_changed(&mut self, now: &Facts, cx: &mut Context<Self>) {
        let n = |facts: &Facts| Some(facts.swarm.as_ref()?.asks()?.n);
        let (was, is) = (n(&self.facts), n(now));
        if was == is {
            return;
        }
        if !self.desk.limits {
            self.desk.set = None;
        }
        // Half a sentence is not lost to a plan that came meanwhile.
        if is.is_none() {
            self.leave_split(cx);
        }
    }

    /// Why what was decided about the ask `n`, on show now, did not happen.
    pub(super) fn undecided(&self, n: usize) -> Option<String> {
        let (decision, why) = self.desk.refused.as_ref()?;
        let about = match decision {
            Decision::Approve(of, _) | Decision::Reject(of, _) => *of,
            _ => return None,
        };
        Some(match about == n {
            true => format!("Not done. {why}"),
            false => "It changed just before that, so nothing was done. Have another look.".into(),
        })
    }
}
