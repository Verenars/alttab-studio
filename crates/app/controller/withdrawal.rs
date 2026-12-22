//! Cards leave the panel as soon as the user closes, minimizes, hides or quits
//! something. A document can still ask to be saved, and an application can
//! refuse to quit or take its time. Look again later and show what is left.

use super::{Controller, generation, tracking, update};
use crate::session::{Session, ask};
use alttab_core::{Deck, Entry, History, State, Window, same_frame};
use alttab_macos::{
    accessibility::{self, AxWindow, Reach},
    permissions,
};
use dispatch2::DispatchQueue;
use objc2_app_kit::{NSEvent, NSRunningApplication};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

/// macOS chooses another key window this soon after one is gone.
const FOCUS_SETTLES: Duration = Duration::from_secs(2);

/// What the user asked an application for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Request {
    /// To close or minimize one window.
    Window,
    Hide,
    Quit,
}

impl Request {
    /// When to look for what is left. A window leaves the screen after its
    /// animation. An application may need longer to put away all of them.
    fn shows_after(self) -> Duration {
        match self {
            Self::Window => Duration::from_millis(800),
            Self::Hide | Self::Quit => Duration::from_secs(2),
        }
    }

    /// How long the focus can still move because of it. An application may
    /// save its documents before it quits.
    fn settles_within(self) -> Duration {
        match self {
            Self::Window | Self::Hide => FOCUS_SETTLES,
            Self::Quit => Duration::from_secs(10),
        }
    }
}

/// The cards taken out of one panel for one request, by entry index.
pub(super) struct Withdrawn {
    generation: u64,
    pid: i32,
    request: Request,
    /// Whether the only card of the application stands for all its windows.
    whole: bool,
    /// Whether one of them stands for a document in the Dock.
    docked: bool,
    cards: Vec<usize>,
}

/// What is left of an application some time after a request.
#[derive(Default)]
struct Remains {
    /// Its windows on every desktop within reach, from front to back.
    open: Vec<Entry>,
    /// Its windows according to the application, if it has answered.
    known: Option<Vec<AxWindow>>,
    hidden: bool,
}

impl Withdrawn {
    /// The windows its cards stood for.
    fn windows(&self, deck: &Deck) -> impl Iterator<Item = u32> {
        let ids = self
            .cards
            .iter()
            .map(|&index| deck.entries()[index].window.id);
        ids.filter(|&id| id != 0)
    }

    /// The cards that have to come back, with their windows as they are now.
    /// Those in `awaited` belong to cards of another request.
    fn returning(
        &self,
        deck: &Deck,
        remains: &Remains,
        awaited: &HashSet<u32>,
    ) -> Vec<(usize, Entry)> {
        // Windows in full screen stay on their desktop when macOS hides the
        // application. A new panel has a single card for all of them.
        if self.request == Request::Hide && remains.hidden {
            return Vec::new();
        }
        let refused = self.request != Request::Window;
        let cards = self.cards.iter().map(|&index| &deck.entries()[index]);
        // Windows with a card on the panel, among these or on its way back.
        let taken = deck.listed().chain(cards.clone());
        let taken = taken.map(|card| card.window.id);
        let mut taken: HashSet<_> = taken.chain(awaited.iter().copied()).collect();
        let mut back = Vec::new();
        for (&index, card) in self.cards.iter().zip(cards) {
            let own = &card.window;
            let same = |w: &Window| own.id != 0 && w.id == own.id;
            let new = |w: &Window| !taken.contains(&w.id);
            let open = |fits: &dyn Fn(&Window) -> bool| {
                let mut windows = remains.open.iter();
                windows.find(|entry| fits(&entry.window)).cloned()
            };
            // WindowServer can withhold titles.
            let titled = |mut entry: Entry| {
                if entry.window.title.is_empty() {
                    entry.window.title.clone_from(&own.title);
                }
                entry
            };
            let unchanged = |stays: bool| stays.then(|| card.clone());
            let now = open(&same).map(titled).or_else(|| match card.state {
                // Any of its windows can represent an application.
                State::Visible | State::Away if self.whole => open(&new),
                State::Visible | State::Away => None,
                // Asking to be saved can bring a document out of the Dock.
                State::Minimized => open(&|w| new(w) && same_document(w, own))
                    .map(titled)
                    .or_else(|| {
                        let known = remains.known.as_ref();
                        unchanged(known.map_or(refused, |list| {
                            list.iter().any(|window| in_dock(window, own))
                        }))
                    }),
                State::Hidden | State::Windowless => open(&new).or_else(|| unchanged(refused)),
            });
            if let Some(entry) = now {
                taken.insert(entry.window.id);
                back.push((index, entry));
            }
        }
        back
    }
}

/// Whether a window on screen is the document that was in the Dock before. An
/// edited document can carry an addition to its title.
fn same_document(window: &Window, docked: &Window) -> bool {
    let (a, b) = (window.title.as_str(), docked.title.as_str());
    same_frame(window.bounds, docked.bounds) && (a.starts_with(b) || b.starts_with(a))
}

fn in_dock(window: &AxWindow, docked: &Window) -> bool {
    window.minimized && window.title == docked.title && same_frame(window.bounds, docked.bounds)
}

impl Controller {
    /// Take cards out but leave the panel open, so that several windows can be
    /// dealt with in a row. Close it once there is nothing left to choose.
    pub(super) fn withdraw(
        &mut self,
        request: Request,
        pid: i32,
        gone: impl Fn(usize, &Entry) -> bool,
    ) -> Option<Withdrawn> {
        self.unsettle(request.settles_within());
        let session = self.active.as_mut()?;
        if request != Request::Window {
            session.leaving.insert(pid);
        }
        let cards = session.deck.withdraw(gone);
        session.thinned = true;
        let docked = |&index: &usize| session.deck.entries()[index].state == State::Minimized;
        let withdrawn = Withdrawn {
            generation: session.generation,
            pid,
            request,
            whole: session.has_one_card(pid),
            docked: cards.iter().any(docked),
            cards,
        };
        session.awaited.extend(withdrawn.windows(&session.deck));
        if session.is_exhausted() {
            self.finish(None);
        } else {
            self.render();
        }
        Some(withdrawn)
    }

    /// Show cards again whose windows are still there.
    fn restore(&mut self, withdrawn: Withdrawn, found: Found) {
        let pid = withdrawn.pid;
        let running = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
            .filter(|app| !app.isTerminated());
        let Some(hidden) = running.map(|app| app.isHidden()) else {
            return;
        };
        self.change(|session, _| {
            if session.generation != withdrawn.generation {
                return false;
            }
            for id in withdrawn.windows(&session.deck) {
                session.awaited.remove(&id);
            }
            let visible = found.visible.into_iter().map(|w| (w, State::Visible));
            let away = found.away.into_iter().map(|w| (w, State::Away));
            let remains = Remains {
                open: visible
                    .chain(away)
                    .filter_map(|(window, state)| session.describe(window, state))
                    .collect(),
                known: found.known,
                hidden,
            };
            let back = withdrawn.returning(&session.deck, &remains, &session.awaited);
            if back.is_empty() {
                return false;
            }
            session.put_back(pid, back, withdrawn.whole.then_some(remains.open.len()));
            true
        });
    }

    /// The cards of an application that has quit lead nowhere.
    pub(super) fn terminated(&mut self, pid: i32) {
        if self.trace {
            eprintln!("gone pid={pid}");
        }
        self.queues.remove(&pid);
        let awaited = |session: &Session| session.leaving.contains(&pid);
        let awaited = self.active.as_ref().is_some_and(awaited);
        if self.change(|session, _| session.drop_application(pid)) || awaited {
            // Another application takes over the focus.
            self.unsettle(FOCUS_SETTLES);
        }
        if self.active.as_ref().is_some_and(Session::is_exhausted) {
            self.finish(None);
        }
    }

    /// Do not go by the focus for a while, since macOS moves it by itself.
    fn unsettle(&mut self, settling: Duration) {
        if let Some(session) = &mut self.active {
            session.unsettle(Instant::now(), settling);
            self.watch_clicks();
        }
    }

    /// Apply what the user did not do here, such as a late answer. If another
    /// card comes under the pointer, a click already on its way must not hit it.
    /// `apply` and the result tell whether the cards are different now.
    pub(super) fn change(&mut self, apply: impl FnOnce(&mut Session, &History) -> bool) -> bool {
        let pointer = NSEvent::mouseLocation();
        let Some(session) = &mut self.active else {
            return false;
        };
        let before = session.card_at(self.panel.locate(pointer));
        if !apply(session, &self.history) {
            return false;
        }
        self.render();
        if let Some(session) = &mut self.active
            && session.card_at(self.panel.locate(pointer)) != before
        {
            session.shifted = Some(Instant::now());
        }
        true
    }
}

/// What WindowServer and the application say about its windows.
struct Found {
    visible: Vec<Window>,
    away: Vec<Window>,
    known: Option<Vec<AxWindow>>,
}

/// Look once, after the application had time to react. This ends with the
/// panel. The next one starts from a new list anyway.
pub(super) fn recheck(withdrawn: Withdrawn) {
    let requested = withdrawn.generation;
    let current = move || generation() == requested;
    if withdrawn.cards.is_empty() || !current() {
        return;
    }
    let pid = withdrawn.pid;
    let delay = withdrawn.request.shows_after();
    tracking::read_later(Some(pid), delay, current, move |mut visible| {
        accessibility::drop_attached(&mut visible, permissions::check_action);
        let away = accessibility::away(&visible, Some(pid)).unwrap_or_else(|message| {
            eprintln!("{message}");
            Vec::new()
        });
        // Only the application knows its documents in the Dock.
        let known = if withdrawn.docked {
            ask(pid, Reach::CurrentDesktop, true).map(|windows| windows.here)
        } else {
            None
        };
        let found = Found {
            visible,
            away,
            known,
        };
        DispatchQueue::main().exec_async(move || {
            update(|app| app.restore(withdrawn, found));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: [f64; 4] = [80., 60., 700., 500.];

    fn card(id: u32, title: &str, state: State) -> Entry {
        Entry {
            window: Window {
                id,
                pid: 7,
                app: "Editör".into(),
                title: title.into(),
                bounds: FRAME,
            },
            screen: 0,
            state,
        }
    }

    fn docked(title: &str) -> AxWindow {
        AxWindow {
            title: title.into(),
            bounds: FRAME,
            minimized: true,
        }
    }

    /// Ask for `request` with these cards. Afterwards `remains` is left.
    fn returning(
        request: Request,
        whole: bool,
        cards: &[Entry],
        remains: &Remains,
    ) -> Vec<(usize, u32, String)> {
        // Window 90 has a card that is not taken out.
        let listed = card(90, "Not", State::Visible);
        let entries = cards.iter().cloned().chain([listed]).collect();
        let mut deck = Deck::new(entries, 0, 0);
        let withdrawn = Withdrawn {
            whole,
            ..withdraw(&mut deck, request, |index| index < cards.len())
        };
        describe(withdrawn.returning(&deck, remains, &HashSet::new()))
    }

    fn withdraw(deck: &mut Deck, request: Request, gone: impl Fn(usize) -> bool) -> Withdrawn {
        Withdrawn {
            generation: 1,
            pid: 7,
            request,
            whole: false,
            docked: false,
            cards: deck.withdraw(|index, _| gone(index)),
        }
    }

    fn describe(back: Vec<(usize, Entry)>) -> Vec<(usize, u32, String)> {
        back.into_iter()
            .map(|(index, entry)| (index, entry.window.id, entry.window.title))
            .collect()
    }

    fn open(windows: &[(u32, &str)]) -> Remains {
        let entry = |&(id, title): &(u32, &str)| card(id, title, State::Visible);
        Remains {
            open: windows.iter().map(entry).collect(),
            ..Remains::default()
        }
    }

    #[test]
    fn only_windows_that_are_still_open_return_to_the_panel() {
        let cards = [40, 41, 42].map(|id| card(id, "Mektup", State::Visible));
        // One title is withheld and one changed when the document was saved.
        let remains = open(&[(42, ""), (90, "Tablo"), (40, "Mektup 2"), (43, "Panel")]);
        for request in [Request::Window, Request::Hide, Request::Quit] {
            assert_eq!(
                returning(request, false, &cards, &remains),
                [(0, 40, "Mektup 2".into()), (2, 42, "Mektup".into())]
            );
            assert!(returning(request, false, &cards, &open(&[])).is_empty());
        }
    }

    #[test]
    fn a_document_that_leaves_the_dock_to_ask_returns_with_its_window() {
        let cards = ["Rapor", "Bütçe"].map(|title| card(0, title, State::Minimized));
        let asks = open(&[(90, "Rapor"), (51, "Bütçe — Düzenlendi"), (50, "")]);
        // Several documents in the Dock often share one frame.
        assert_eq!(
            returning(Request::Quit, false, &cards, &asks),
            [
                (0, 50, "Rapor".into()),
                (1, 51, "Bütçe — Düzenlendi".into())
            ]
        );
        let mut elsewhere = open(&[(50, "Rapor")]);
        elsewhere.open[0].window.bounds[2] = 720.;
        assert!(returning(Request::Window, false, &cards[..1], &elsewhere).is_empty());
    }

    #[test]
    fn a_title_that_arrives_after_the_request_is_not_lost() {
        let mut deck = Deck::new(vec![card(40, "", State::Visible)], 0, 0);
        let withdrawn = withdraw(&mut deck, Request::Window, |_| true);
        assert!(deck.enrich(7, |_| Some("Mektup"), Vec::new()));
        assert_eq!(
            describe(withdrawn.returning(&deck, &open(&[(40, "")]), &HashSet::new())),
            [(0, 40, "Mektup".into())]
        );
    }

    #[test]
    fn a_document_minimized_here_can_come_back_through_its_second_card() {
        let mut deck = Deck::new(vec![card(40, "Rapor", State::Visible)], 0, 0);
        let minimized = withdraw(&mut deck, Request::Window, |_| true);
        let awaited = HashSet::new();
        assert!(minimized.returning(&deck, &open(&[]), &awaited).is_empty());
        // The application answers late and lists it in the Dock.
        assert!(deck.enrich(7, |_| None, vec![card(0, "Rapor", State::Minimized)]));
        let closed = withdraw(&mut deck, Request::Window, |index| index == 1);
        // The window keeps its identifier when it leaves the Dock to ask.
        assert_eq!(
            describe(closed.returning(&deck, &open(&[(40, "Rapor")]), &awaited)),
            [(1, 40, "Rapor".into())]
        );
    }

    #[test]
    fn a_window_the_user_also_wants_gone_returns_only_on_its_own_card() {
        let cards = vec![
            card(0, "Adsız 2", State::Minimized),
            card(50, "Adsız", State::Visible),
        ];
        let mut deck = Deck::new(cards, 0, 0);
        let docked = withdraw(&mut deck, Request::Window, |index| index == 0);
        let visible = withdraw(&mut deck, Request::Window, |index| index == 1);
        // Both have the same frame, and WindowServer withholds the titles.
        let asks = open(&[(50, "")]);
        let awaited = visible.windows(&deck).collect();
        assert!(docked.returning(&deck, &asks, &awaited).is_empty());
        let awaited = docked.windows(&deck).collect();
        assert_eq!(
            describe(visible.returning(&deck, &asks, &awaited)),
            [(1, 50, "Adsız".into())]
        );
    }

    #[test]
    fn a_document_that_stays_in_the_dock_returns_unless_it_closed() {
        let cards = [card(0, "Rapor", State::Minimized)];
        let back = [(0, 0, "Rapor".to_owned())];
        for (known, request, expected) in [
            (
                Some(vec![docked("Bütçe"), docked("Rapor")]),
                Request::Window,
                &back[..],
            ),
            (Some(vec![docked("Bütçe")]), Request::Window, &[]),
            (Some(vec![docked("Bütçe")]), Request::Quit, &[]),
            // Without an answer, only a refusal says that nothing has changed.
            (None, Request::Window, &[]),
            (None, Request::Quit, &back),
        ] {
            let remains = Remains {
                known,
                ..Remains::default()
            };
            assert_eq!(returning(request, false, &cards, &remains), expected);
        }
    }

    #[test]
    fn a_card_for_an_application_returns_while_the_application_stays() {
        for state in [State::Hidden, State::Windowless] {
            let cards = [card(0, "", state)];
            let left = returning(Request::Quit, false, &cards, &open(&[]));
            assert_eq!(left, [(0, 0, String::new())]);
            // It came forward to ask something.
            let asks = open(&[(60, "Kaydedilsin mi?")]);
            let left = returning(Request::Quit, false, &cards, &asks);
            assert_eq!(left, [(0, 60, "Kaydedilsin mi?".into())]);
        }
        // Its first window has closed already, another one asks to be saved.
        let cards = [card(40, "Mektup", State::Visible)];
        let asks = open(&[(41, "")]);
        assert_eq!(
            returning(Request::Quit, true, &cards, &asks),
            [(0, 41, String::new())]
        );
        assert!(returning(Request::Quit, false, &cards, &asks).is_empty());
        assert!(returning(Request::Quit, true, &cards, &open(&[])).is_empty());
    }

    #[test]
    fn a_hidden_application_keeps_its_windows_in_full_screen_to_itself() {
        let cards = [
            card(40, "Mektup", State::Away),
            card(0, "Rapor", State::Minimized),
        ];
        let mut remains = open(&[(40, "Mektup")]);
        remains.known = Some(vec![docked("Rapor")]);
        assert_eq!(returning(Request::Hide, false, &cards, &remains).len(), 2);
        remains.hidden = true;
        assert!(returning(Request::Hide, false, &cards, &remains).is_empty());
        // It was hidden before and does not want to quit.
        assert_eq!(returning(Request::Quit, false, &cards, &remains).len(), 2);
    }
}
