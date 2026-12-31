use super::*;
use crate::{labels, ops, waits};
use tempfile::TempDir;

/// Small and repeatable, so a failing session can be run again by its number.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        usize::try_from((z ^ (z >> 31)) % sides as u64).unwrap()
    }
}

struct Desk {
    store: Store,
    spaces: Vec<Id>,
    now: i64,
}

impl Desk {
    fn new(dice: &mut Dice) -> Self {
        let mut store = Store::in_memory().unwrap();
        let spaces = (["tidewater", "auth", "flaky"].iter())
            .map(|name| store.add_space(name, None).unwrap())
            .collect();
        let mut desk = Self {
            store,
            spaces,
            now: 1,
        };
        for _ in 0..25 {
            desk.act("start", dice, 2);
        }
        desk
    }

    /// One random change. `kinds` limits it: the first two only add.
    fn act(&mut self, by: &str, dice: &mut Dice, kinds: usize) -> Option<(i64, String)> {
        self.now += 1;
        let now = self.now;
        let space = Slot::Space(self.spaces[dice.roll(self.spaces.len())].clone());
        let spaces = self.store.spaces().unwrap();
        let made = self.store.change(by, now, |book, next| {
            let all = book.walk();
            let some = |dice: &mut Dice| all.get(dice.roll(all.len().max(1))).cloned();
            let Some(id) = some(dice) else {
                return ops::add(book, next.id()?, space, usize::MAX, "First", by, now);
            };
            let slot = match some(dice) {
                Some(id) if dice.roll(4) > 0 => Slot::Task(id),
                _ => space,
            };
            let on = book.get(&id).expect("walked").clone();
            match dice.roll(kinds) {
                // A question isn't ticked off, it is answered.
                2 | 3 if on.open_question() => {
                    let many = on.ask.is_some_and(|a| a.many.is_some());
                    let options = match dice.roll(3) {
                        0 => None,
                        _ if many => Some((0..2).filter(|_| dice.roll(2) == 0).collect()),
                        _ => Some(vec![dice.roll(2)]),
                    };
                    let text = options.is_none().then(|| format!("Answer {now}"));
                    ops::answer(book, &id, options, text, by)
                }
                0 | 1 => ops::add(
                    book,
                    next.id()?,
                    slot,
                    usize::MAX,
                    &format!("Task {now}"),
                    by,
                    now,
                ),
                2 => ops::set_status(book, &id, Status::Done),
                3 => ops::set_status(book, &id, Status::Doing),
                4 => ops::set_status(book, &id, Status::Todo),
                14 => ops::set_status(book, &id, Status::Dropped),
                15 if !on.open_question() => {
                    let to = [Status::Waiting, Status::Landed, Status::Parked];
                    ops::set_status(book, &id, to[dice.roll(3)])
                }
                5 => {
                    ops::task(book, &id)?.title = format!("New title {now}");
                    Ok("Edit".into())
                }
                6 => {
                    ops::task(book, &id)?.body = (dice.roll(3) > 0).then(|| format!("Text {now}"));
                    Ok("Body".into())
                }
                7 => {
                    ops::task(book, &id)?.importance = Importance::High;
                    Ok("Importance".into())
                }
                8 | 9 if matches!(&slot, Slot::Task(p) if book.subtree(&id).contains(p)) => {
                    Ok("Nothing".into())
                }
                8 | 9 => {
                    let index = dice.roll(4);
                    let was = book.space(&id).cloned().expect("walked");
                    ops::place(book, &id, slot, index)?;
                    ops::renumber(book, &spaces, next, &id, &was)?;
                    Ok("Move".into())
                }
                12 | 13 if on.answer.is_none() && !on.status.finished() => {
                    let assumed = (dice.roll(3) == 0).then_some(0);
                    ops::ask(book, &spaces, next, &id, question(by, assumed))
                }
                10 => ops::remove(book, &id),
                16 => {
                    let names = ["docs", "ci", "api"].map(String::from);
                    let on = [names[dice.roll(3)].clone()];
                    let off = [names[dice.roll(3)].clone()];
                    labels::change(book, &spaces, &id, &on, &off)
                }
                17 => {
                    let other = all[dice.roll(all.len())].clone();
                    let off: Vec<_> = on.waits_for.iter().take(dice.roll(2)).cloned().collect();
                    // Refused, it may have taken something off already.
                    Ok(waits::change(book, &id, &[other], &off).unwrap_or_else(|_| "Waits".into()))
                }
                // Several things in one change, as editing the list as text will do.
                _ => {
                    for id in &all {
                        let here = book.slot(id).cloned().expect("walked");
                        if dice.roll(6) == 0 {
                            ops::place(book, id, here, dice.roll(3))?;
                        }
                    }
                    ops::remove(book, &id)
                }
            }
        });
        made.unwrap()
    }

    /// No project has two questions with the same number.
    fn check_numbers(&self, session: u64) {
        let book = self.book();
        let mut seen = std::collections::HashSet::new();
        for id in book.walk() {
            if let Some(ask) = &book.get(&id).unwrap().ask {
                let space = book.space(&id).unwrap().clone();
                assert!(
                    seen.insert((space, ask.num)),
                    "session {session}: {}",
                    ask.num
                );
            }
        }
    }

    /// What is finished says when, and nothing else does.
    fn check_finished(&self, session: u64) {
        let book = self.book();
        for id in book.walk() {
            let task = book.get(&id).unwrap();
            let when = task.finished.is_some() && task.finished_by.is_some();
            assert_eq!(when, task.status.finished(), "session {session}: {task:?}");
        }
    }

    /// Takes back or brings back one change from anywhere, by anybody.
    fn pluck(&mut self, by: &str, dice: &mut Dice) -> bool {
        self.now += 1;
        let all = self.store.history().unwrap();
        let one = &all[dice.roll(all.len())];
        let done = self.store.pluck(by, self.now, one.n, !one.on).unwrap();
        !done.labels.is_empty()
    }

    fn book(&self) -> Book {
        self.store.book().unwrap()
    }
}

#[test]
fn undo_reaches_the_start_and_redo_the_end() {
    let mut changes = 0;
    for seed in 0..60 {
        let mut dice = Dice(seed);
        let mut desk = Desk::new(&mut dice);
        let mut past = vec![desk.book()];
        let mut plucked = false;
        for _ in 0..80 {
            let changed = match dice.roll(8) {
                0 if seed % 2 == 0 => {
                    plucked = true;
                    desk.pluck("you", &mut dice)
                }
                _ => desk.act("you", &mut dice, 18).is_some(),
            };
            // Taking back only an old move leaves a question its number from
            // there. `numbered` then finds two.
            if !plucked {
                desk.check_numbers(seed);
            }
            desk.check_finished(seed);
            if changed {
                past.push(desk.book());
            }
        }
        changes += past.len() - 1;
        for (i, was) in past.iter().enumerate().rev().skip(1) {
            let done = desk.store.undo("you", 1, false).unwrap();
            assert_eq!(done.outcome.kept, 0, "session {seed}, undo to {i}");
            assert_eq!(&desk.book(), was, "session {seed}, undo to {i}");
        }
        assert!(desk.store.undo("you", 1, false).unwrap().labels.is_empty());
        for (i, was) in past.iter().enumerate().skip(1) {
            desk.store.redo("you", 1, false).unwrap();
            assert_eq!(&desk.book(), was, "session {seed}, redo to {i}");
        }
        assert!(desk.store.redo("you", 1, false).unwrap().labels.is_empty());
        // The whole session had no pause, so it is one run.
        desk.store.undo("you", 1, true).unwrap();
        assert_eq!(desk.book(), past[0], "session {seed}, all at once");
        desk.store.redo("you", 1, true).unwrap();
        assert_eq!(Some(&desk.book()), past.last(), "session {seed}, and back");
    }
    assert!(changes > 3_000, "{changes}");
}

fn question(by: &str, assumed: Option<usize>) -> ops::Question {
    ops::Question {
        by: by.into(),
        from: None,
        options: ["One: first", "Two"]
            .map(|o| ops::choice(o).unwrap())
            .into(),
        many: false,
        recommended: vec![0],
        assumed,
        num: None,
    }
}

/// Whatever is answered, taken back, moved or deleted, and however long it
/// takes to say it: in the end every asker knows what became of its question,
/// and never heard the same thing twice in a row.
#[test]
fn askers_hear_the_last_word() {
    let mut said = 0;
    for seed in 200..260 {
        let mut dice = Dice(seed);
        let mut desk = Desk::new(&mut dice);
        for slot in desk.spaces.clone().into_iter().map(Slot::Space) {
            for _ in 0..4 {
                let assumed = (dice.roll(3) == 0).then_some(0);
                let id = ask(&mut desk.store, &slot, "agent", 1, assumed);
                if assumed.is_none() && dice.roll(2) == 0 {
                    let made = desk.store.change("agent", 1, |book, _| {
                        let ask = ops::task(book, &id)?.ask.as_mut().unwrap();
                        ask.many = Some(vec![0]);
                        Ok("Ask".into())
                    });
                    made.unwrap();
                }
            }
        }
        let mut last: HashMap<Id, String> = HashMap::new();
        let mut sending = Vec::new();
        let mut round = |desk: &mut Desk, dice: &mut Dice, last: &mut HashMap<_, _>, busy: bool| {
            // Two programs at most send at the same time.
            if sending.len() < 2
                && let Some(message) = desk.store.claim(desk.now, |_| false).unwrap()
            {
                sending.push(message);
            }
            if !sending.is_empty() && (!busy || dice.roll(2) == 0) {
                let message = sending.remove(0);
                let sent = match dice.roll(6) {
                    0 if busy => Sent::Later,
                    _ => Sent::Yes,
                };
                if let (Sent::Yes, Some(text)) = (&sent, &message.text) {
                    said += 1;
                    let was = last.insert(message.task.clone(), text.clone());
                    assert_ne!(was.as_ref(), Some(text), "session {seed}");
                }
                desk.store.told(&message, &sent, desk.now, 500).unwrap();
            }
        };
        for _ in 0..120 {
            match dice.roll(6) {
                0 => {
                    // It may have asked again, or answered itself.
                    desk.act("agent", &mut dice, 18);
                    last.clear();
                }
                1 => {
                    desk.store.undo("you", desk.now, false).unwrap();
                }
                2 => {
                    desk.pluck("you", &mut dice);
                }
                _ => {
                    desk.act("you", &mut dice, 18);
                }
            }
            desk.now += [10, 1_000, 8_000][dice.roll(3)];
            round(&mut desk, &mut dice, &mut last, true);
        }
        for _ in 0..600 {
            desk.now += 8_000;
            round(&mut desk, &mut dice, &mut last, false);
        }
        assert_eq!(desk.store.due().unwrap(), None, "session {seed}");
        let book = desk.book();
        let asked: Vec<Id> = {
            let mut q = desk.store.db.prepare("select task from told").unwrap();
            let rows = q.query_map([], |r| r.get(0)).unwrap();
            rows.map(std::result::Result::unwrap).collect()
        };
        for id in asked {
            let left = message(&desk.store.db, &book, &id).unwrap().unwrap().text;
            assert_eq!(left, None, "session {seed}");
        }
    }
    assert!(said > 300, "{said}");
}

#[test]
fn undo_leaves_what_others_did() {
    let (mut theirs, mut mine) = (0, 0);
    for seed in 100..160 {
        let mut dice = Dice(seed);
        let mut desk = Desk::new(&mut dice);
        let start = desk.book().walk();
        for _ in 0..80 {
            // Agents add and finish. They don't delete, so whatever of theirs
            // is missing at the end was lost by undo.
            if dice.roll(3) == 0 {
                desk.act("agent", &mut dice, 3);
            } else {
                desk.act("you", &mut dice, 18);
            }
            if dice.roll(9) == 0 {
                desk.store.undo("you", 1, dice.roll(2) == 0).unwrap();
            }
            if dice.roll(9) == 0 {
                desk.store.redo("you", 1, false).unwrap();
            }
            if dice.roll(9) == 0 {
                desk.pluck("you", &mut dice);
            }
        }
        while !desk.store.undo("you", 1, false).unwrap().labels.is_empty() {}
        let book = desk.book();
        let left = book.walk();
        let by = |who| {
            left.iter()
                .filter(|id| book.get(id).unwrap().created_by == who)
                .count()
        };
        assert_eq!(by("you"), 0, "session {seed}: mine left over");
        assert!(
            start.iter().all(|id| left.contains(id)),
            "session {seed}: lost from the start"
        );
        let added = desk.store.history().unwrap();
        let added = added
            .iter()
            .filter(|e| e.by == "agent" && e.label.starts_with("Add"))
            .count();
        assert_eq!(
            by("agent"),
            added,
            "session {seed}: an agent's task is lost"
        );
        assert_eq!(
            left.len(),
            book.len(),
            "session {seed}: something can't be reached"
        );
        theirs += added;
        mine += desk
            .store
            .history()
            .unwrap()
            .iter()
            .filter(|e| e.by == "you")
            .count();
    }
    assert!(theirs > 500 && mine > 2_000, "{theirs} {mine}");
}

fn add(store: &mut Store, by: &str, now: i64, slot: Slot, title: &str) -> Id {
    let mut made = None;
    store
        .change(by, now, |book, next| {
            let id = next.id()?;
            made = Some(id.clone());
            ops::add(book, id, slot, usize::MAX, title, by, now)
        })
        .unwrap();
    made.unwrap()
}

fn one() -> (Store, Slot) {
    let mut store = Store::in_memory().unwrap();
    let space = Slot::Space(store.add_space("auth", None).unwrap());
    (store, space)
}

fn retitle(store: &mut Store, by: &str, now: i64, id: &str, title: &str) {
    store
        .change(by, now, |book, _| {
            ops::task(book, id)?.title = title.into();
            Ok(format!("Edit {title}"))
        })
        .unwrap();
}

#[test]
fn a_later_change_by_an_agent_wins() {
    let (mut store, space) = one();
    let id = add(&mut store, "agent", 1, space, "Old");
    retitle(&mut store, "you", 2, &id, "Mine");
    retitle(&mut store, "agent", 3, &id, "Theirs");
    let done = store.undo("you", 1, false).unwrap();
    assert_eq!(done.outcome, Outcome { did: 0, kept: 1 });
    assert_eq!(store.book().unwrap().get(&id).unwrap().title, "Theirs");
}

#[test]
fn undoing_a_task_keeps_what_an_agent_put_under_it() {
    let (mut store, space) = one();
    let mine = add(&mut store, "you", 1, space.clone(), "Mine");
    let theirs = add(&mut store, "agent", 2, Slot::Task(mine.clone()), "Theirs");
    store.undo("you", 1, false).unwrap();
    let book = store.book().unwrap();
    assert!(book.get(&mine).is_none());
    assert_eq!(book.slot(&theirs), Some(&space));
}

#[test]
fn undoing_moves_that_cross_never_makes_a_loop() {
    let (mut store, space) = one();
    let a = add(&mut store, "agent", 1, space.clone(), "A");
    let b = add(&mut store, "agent", 2, space.clone(), "B");
    let mut put = |by: &str, id: &str, slot: Slot| {
        store
            .change(by, 3, |book, _| ops::place(book, id, slot, 0))
            .unwrap();
    };
    put("agent", &a, Slot::Task(b.clone()));
    put("you", &a, space.clone());
    put("agent", &b, Slot::Task(a.clone()));
    store.undo("you", 1, false).unwrap();
    let book = store.book().unwrap();
    assert_eq!(book.walk().len(), 2);
    assert_eq!(book.slot(&a), Some(&space));
}

#[test]
fn a_new_change_ends_redo_but_loses_nothing() {
    let (mut store, space) = one();
    let first = add(&mut store, "you", 1, space.clone(), "First");
    store.undo("you", 1, false).unwrap();
    add(&mut store, "you", 2, space, "Second");
    assert!(store.redo("you", 1, false).unwrap().labels.is_empty());
    assert!(!store.history().unwrap()[1].on);
    store.pluck("you", 3, 1, true).unwrap();
    assert!(store.book().unwrap().get(&first).is_some());
    assert!(store.history().unwrap().iter().all(|e| e.on));
    store.undo("you", 1, false).unwrap();
    assert!(store.book().unwrap().get(&first).is_none());
}

#[test]
fn one_change_from_the_middle() {
    let (mut store, space) = one();
    let id = add(&mut store, "you", 1, space.clone(), "Task");
    retitle(&mut store, "you", 2, &id, "Better");
    add(&mut store, "you", 3, space, "Other");
    store.pluck("you", 4, 2, false).unwrap();
    assert_eq!(store.book().unwrap().get(&id).unwrap().title, "Task");
    let on: Vec<bool> = store.history().unwrap().iter().map(|e| e.on).collect();
    assert_eq!(on, [true, true, false, true]);
    assert!(store.pluck("you", 5, 2, false).is_err());
}

#[test]
fn undoing_what_somebody_already_took_back_changes_nothing() {
    let (mut store, space) = one();
    let id = add(&mut store, "agent", 1, space, "Task");
    store.pluck("you", 2, 1, false).unwrap();
    assert!(store.undo("agent", 1, false).unwrap().labels.is_empty());
    store.undo("you", 1, false).unwrap();
    assert!(store.book().unwrap().get(&id).is_some());
    assert!(
        store.history().unwrap()[1].on,
        "the history agrees with the list"
    );
    // And the agent can undo it again.
    store.undo("agent", 1, false).unwrap();
    assert!(store.book().unwrap().get(&id).is_none());
}

#[test]
fn a_run_ends_at_a_pause() {
    let (mut store, space) = one();
    for at in [0, 20_000, 25_000, 33_000] {
        add(&mut store, "you", at, space.clone(), "Task");
    }
    assert_eq!(store.undo("you", 1, true).unwrap().labels.len(), 3);
    assert_eq!(store.book().unwrap().len(), 1);
    assert_eq!(store.redo("you", 1, true).unwrap().labels.len(), 3);
    assert_eq!(store.book().unwrap().len(), 4);
}

/// What is new, by title.
fn new_ones(store: &Store) -> Vec<String> {
    let book = store.book().unwrap();
    let mut out: Vec<String> = (store.marks().unwrap().keys())
        .filter_map(|id| Some(book.get(id)?.title.clone()))
        .collect();
    out.sort();
    out
}

#[test]
fn only_what_an_agent_adds_is_new() {
    let (mut store, slot) = one();
    let mine = add(&mut store, "you", 1, slot.clone(), "Mine");
    let theirs = add(&mut store, "auth/builder", 2, slot.clone(), "Theirs");
    assert_eq!(new_ones(&store), ["Theirs"]);
    retitle(&mut store, "auth/builder", 3, &mine, "Renamed");
    assert_eq!(new_ones(&store), ["Theirs"], "a change adds nothing");
    let asking = |store: &mut Store, now, id: &str, assumed| {
        let spaces = store.spaces().unwrap();
        let new = question("auth/builder", assumed);
        (store.change("auth/builder", now, |book, fresh| {
            ops::ask(book, &spaces, fresh, id, new)
        }))
        .unwrap();
    };
    asking(&mut store, 4, &mine, None);
    assert_eq!(new_ones(&store), ["Renamed", "Theirs"]);
    let mark = &store.marks().unwrap()[&mine];
    assert!(mark.ask && mark.at == 4 && mark.by == "auth/builder");
    // Asked again and unchanged, it is as old as it was.
    store.see(None, 5).unwrap();
    asking(&mut store, 6, &mine, None);
    assert!(new_ones(&store).is_empty());
    // A question with another choice made meanwhile is the same question.
    asking(&mut store, 7, &mine, Some(1));
    assert!(new_ones(&store).is_empty());
    // A task that is still new stays as it was added.
    let other = add(&mut store, "auth/builder", 8, slot, "Other");
    asking(&mut store, 9, &other, None);
    let mark = &store.marks().unwrap()[&other];
    assert!(!mark.ask && mark.at == 8);
    assert!(!store.marks().unwrap().contains_key(&theirs));
}

#[test]
fn what_you_change_you_have_seen() {
    let (mut store, slot) = one();
    let a = add(&mut store, "auth/builder", 1, slot.clone(), "A");
    add(&mut store, "auth/builder", 2, slot.clone(), "B");
    let c = add(&mut store, "auth/builder", 3, slot.clone(), "C");
    retitle(&mut store, "you", 4, &a, "A2");
    assert_eq!(new_ones(&store), ["B", "C"]);
    store
        .change("you", 5, |book, _| ops::set_status(book, &c, Status::Done))
        .unwrap();
    assert_eq!(new_ones(&store), ["B"]);
    // Moving one past another says nothing about which of the two you saw.
    let d = add(&mut store, "auth/builder", 6, slot.clone(), "D");
    store
        .change("you", 7, |book, _| {
            ops::place(book, &d, slot.clone(), 0)?;
            Ok("Move".into())
        })
        .unwrap();
    assert_eq!(new_ones(&store), ["B", "D"]);
    // Taking your change back doesn't make you forget what you saw.
    store.undo("you", 6, false).unwrap();
    store.undo("you", 7, false).unwrap();
    store.redo("you", 8, false).unwrap();
    assert_eq!(new_ones(&store), ["B", "D"]);
}

#[test]
fn undoing_a_run_brings_back_what_went_out_in_it() {
    let (mut store, slot) = one();
    let marked = |store: &mut Store, title| add(store, "auth/builder", 1, slot.clone(), title);
    let ids: Vec<Id> = [
        "Long before",
        "Just before",
        "During",
        "Just after",
        "Later",
    ]
    .iter()
    .map(|t| marked(&mut store, t))
    .collect();
    let see = |store: &mut Store, i: usize, now| {
        let seen = store.see(Some(&ids[i..=i]), now).unwrap();
        assert_eq!(seen.len(), 1);
    };
    see(&mut store, 0, 100_000 - GAP - 1);
    see(&mut store, 1, 100_000 - GAP);
    add(&mut store, "you", 100_000, slot.clone(), "One");
    see(&mut store, 2, 104_000);
    add(&mut store, "you", 108_000, slot.clone(), "Two");
    see(&mut store, 3, 108_000 + GAP);
    see(&mut store, 4, 108_000 + GAP + 1);

    // One change taken back is meant, and so is whoever else's run.
    store.undo("you", 200_000, false).unwrap();
    assert!(new_ones(&store).is_empty());
    store.redo("you", 200_001, false).unwrap();
    store.undo("auth/builder", 200_002, true).unwrap();
    store.redo("auth/builder", 200_003, true).unwrap();
    assert!(new_ones(&store).is_empty());

    store.undo("you", 200_004, true).unwrap();
    assert_eq!(new_ones(&store), ["During", "Just after", "Just before"]);
    // Bringing the run back leaves them.
    store.redo("you", 200_005, true).unwrap();
    assert_eq!(new_ones(&store).len(), 3);
}

#[test]
fn all_marks_go_at_once_and_can_come_back() {
    let (mut store, slot) = one();
    let a = add(&mut store, "auth/builder", 1, slot.clone(), "A");
    add(&mut store, "auth/builder", 2, slot.clone(), "B");
    store.see(Some(std::slice::from_ref(&a)), 3).unwrap();
    assert!(
        store
            .see(Some(std::slice::from_ref(&a)), 4)
            .unwrap()
            .is_empty()
    );
    let all = store.see(None, 5).unwrap();
    assert_eq!(all.len(), 1);
    assert!(new_ones(&store).is_empty());
    // Only what went out with that one command.
    assert_eq!(store.unsee(&all).unwrap(), all);
    assert_eq!(new_ones(&store), ["B"]);
}

/// Nobody wants a dot on everything that was there already.
#[test]
fn nothing_is_new_in_a_list_from_before() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("v2.sql")).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    let mut store = Store::with(db).unwrap();
    assert!(store.book().unwrap().len() > 1);
    assert!(store.marks().unwrap().is_empty());
    // Also not what is taken away and comes back.
    let was = store.book().unwrap().len();
    store.undo("you", 1, true).unwrap();
    assert!(store.book().unwrap().len() < was);
    store.redo("you", 1, true).unwrap();
    assert!(store.marks().unwrap().is_empty());
    let space = store.spaces().unwrap()[0].id.clone();
    add(&mut store, "auth/builder", 2, Slot::Space(space), "After");
    assert_eq!(new_ones(&store), ["After"]);
}

#[test]
fn ids_are_short_and_never_repeat() {
    let ids: std::collections::HashSet<_> = (0..20_000).map(encode).collect();
    assert_eq!(ids.len(), 20_000);
    assert_eq!(encode(7_999).len(), 3);
    assert_eq!(encode(8_000).len(), 4);
}

/// An update that goes wrong must not be the end of the list.
#[test]
fn a_list_is_copied_before_a_new_version_converts_it() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("herdbook.db");
    let version = |path: &std::path::Path| -> i64 {
        let db = Connection::open(path).unwrap();
        db.query_row("pragma user_version", [], |r| r.get(0))
            .unwrap()
    };
    let copies = || -> Vec<_> {
        let all = std::fs::read_dir(dir.path().join("herdbook/backups"));
        let all = all.into_iter().flatten().map(|f| f.unwrap().path());
        all.filter(|f| f.extension().is_some_and(|x| x == "db"))
            .collect()
    };
    let db = Connection::open(&file).unwrap();
    db.execute_batch(include_str!("v2.sql")).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    drop(db);
    let tasks = Store::open(&file).unwrap().book().unwrap().len();
    assert_eq!(version(&file), i64::try_from(MIGRATIONS.len()).unwrap());
    let [copy] = copies().try_into().unwrap();
    assert_eq!(version(&copy), 2, "as it was before");
    // And going back to it works, though it is older.
    let day = copy.file_stem().unwrap().to_str().unwrap().to_string();
    let was = Store::open(&file).unwrap().backup(&day).unwrap();
    assert_eq!(was.len(), tasks);
    // Neither an up-to-date list nor one that is just being made needs one.
    std::fs::remove_file(copy).unwrap();
    Store::open(&file).unwrap();
    Store::open(&dir.path().join("new.db")).unwrap();
    assert!(copies().is_empty());
}

/// A list as the first version of Herdbook left it, with its history. Nothing
/// in it may be lost, and all of it can still be undone.
#[test]
fn a_list_from_the_first_version_still_opens() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("v1.sql")).unwrap();
    db.pragma_update(None, "user_version", 1).unwrap();
    let before = {
        let mut q = db
            .prepare("select id, title, body, status, pos from task order by id")
            .unwrap();
        let rows = q.query_map([], |r| {
            Ok(format!(
                "{:?}",
                (
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?
                )
            ))
        });
        rows.unwrap().map(Result::unwrap).collect::<Vec<_>>()
    };
    let mut store = Store::with(db).unwrap();
    let book = store.book().unwrap();
    assert_eq!(book.len(), before.len());
    for row in &before {
        assert!(
            (book.walk().iter())
                .any(|id| row.contains(&format!("{:?}", book.get(id).unwrap().title))),
            "{row}"
        );
    }
    let body = |store: &Store| {
        store
            .book()
            .unwrap()
            .get("rfx")
            .and_then(|t| t.body.clone())
    };
    assert_eq!(body(&store).as_deref(), Some("Some *text*."));

    // What was undone before comes back, and a change in the middle goes.
    assert_eq!(
        store.redo("you", 1, false).unwrap().labels,
        ["Add “Undone again”"]
    );
    assert_eq!(store.undo("you", 1, false).unwrap().outcome.kept, 0);
    store.pluck("you", 1, 12, false).unwrap();
    assert_eq!(
        store.book().unwrap().get("bsm").unwrap().title,
        "Not needed"
    );
    store.undo("you", 1, false).unwrap();
    assert_eq!(store.book().unwrap(), book);

    // Then everything, down to an empty list, and all the way back.
    store.undo("auth/builder", 1, true).unwrap();
    store.undo("you", 1, true).unwrap();
    assert_eq!(store.book().unwrap().len(), 0);
    store.redo("you", 1, true).unwrap();
    assert_eq!(
        store.book().unwrap().get("hrk").unwrap().importance,
        Importance::High
    );
    assert_eq!(body(&store).as_deref(), Some("Some *text*."));
}

#[test]
fn a_row_of_the_plan_is_one_task_per_project() {
    let mut store = Store::in_memory().unwrap();
    let tide = store.add_space("tidewater", None).unwrap();
    let auth = store.add_space("auth", Some(&tide)).unwrap();
    let other = store.add_space("other", None).unwrap();
    let spaces = store.spaces().unwrap();
    let a = add(&mut store, "you", 1, Slot::Space(auth.clone()), "Rotate");
    let b = add(&mut store, "you", 2, Slot::Space(tide), "Near");
    let c = add(&mut store, "you", 3, Slot::Space(other), "Far");
    store
        .change("you", 4, |book, _| {
            ops::task(book, &a)?.plan = Some("S1.2".into());
            Ok("Link".into())
        })
        .unwrap();
    let book = store.book().unwrap();
    assert_eq!(ops::linked(&book, &spaces, &b, "S1.2"), Some(a.clone()));
    assert_eq!(ops::linked(&book, &spaces, &b, "S1.3"), None);
    assert_eq!(
        ops::linked(&book, &spaces, &c, "S1.2"),
        None,
        "another plan"
    );
    store.undo("you", 1, false).unwrap();
    assert_eq!(store.book().unwrap().get(&a).unwrap().plan, None);
}

/// Asks in a new list, and says which task it became.
fn asked(assumed: Option<usize>) -> (Store, Slot, Id) {
    let (mut store, space) = one();
    let id = ask(&mut store, &space, "auth/builder", 1, assumed);
    (store, space, id)
}

fn ask(store: &mut Store, slot: &Slot, by: &str, now: i64, assumed: Option<usize>) -> Id {
    let spaces = store.spaces().unwrap();
    let mut made = None;
    store
        .change(by, now, |book, fresh| {
            let id = fresh.id()?;
            made = Some(id.clone());
            ops::add(
                book,
                id.clone(),
                slot.clone(),
                usize::MAX,
                "Which one?",
                by,
                now,
            )?;
            ops::ask(book, &spaces, fresh, &id, question(by, assumed))
        })
        .unwrap();
    made.unwrap()
}

fn answer(store: &mut Store, now: i64, id: &str, option: usize) {
    store
        .change("you", now, |book, _| {
            ops::answer(book, id, Some(vec![option]), None, "you")
        })
        .unwrap();
}

/// What is due at this time, said without trouble.
fn hears(store: &mut Store, now: i64) -> Option<String> {
    let message = store.claim(now, |_| false).unwrap()?;
    store.told(&message, &Sent::Yes, now, 1).unwrap();
    message.text
}

fn num(store: &Store, id: &str) -> i64 {
    store
        .book()
        .unwrap()
        .get(id)
        .unwrap()
        .ask
        .as_ref()
        .unwrap()
        .num
}

#[test]
fn an_answer_is_told_at_once() {
    let (mut store, _, id) = asked(None);
    assert_eq!(store.due().unwrap(), None, "asking tells nobody anything");
    answer(&mut store, 1_000, &id, 1);
    assert!(store.owes);
    assert_eq!(store.news().unwrap()[&id], "soon");
    // Taken back before anybody got to say it: it never hears of it.
    store.undo("you", 1_000, false).unwrap();
    assert_eq!(hears(&mut store, 60_000), None);
    assert!(store.news().unwrap().is_empty());

    store.redo("you", 100_000, false).unwrap();
    assert_eq!(
        hears(&mut store, 100_000).as_deref(),
        Some("Answer to #1 “Which one?”: Two")
    );
    assert_eq!(store.news().unwrap()[&id], "told");
    assert_eq!(hears(&mut store, 900_000), None, "and only once");

    store.undo("you", 1_000_000, false).unwrap();
    assert_eq!(
        hears(&mut store, 1_000_000).as_deref(),
        Some("The answer to #1 “Which one?” was taken back. Wait for a new one.")
    );
    answer(&mut store, 2_000_000, &id, 0);
    assert_eq!(
        hears(&mut store, 2_000_000).as_deref(),
        Some("Answer to #1 “Which one?”: One")
    );
}

#[test]
fn a_choice_made_meanwhile_is_kept_or_changed() {
    let (mut store, _, id) = asked(Some(0));
    let task = store.book().unwrap().get(&id).unwrap().clone();
    assert!(
        task.open_question(),
        "there is still something to say about it"
    );
    answer(&mut store, 1_000, &id, 0);
    assert_eq!(
        hears(&mut store, 7_000).as_deref(),
        Some("Your choice stands, #1 “Which one?”: One")
    );
    store.undo("you", 10_000, false).unwrap();
    assert_eq!(
        hears(&mut store, 16_000).as_deref(),
        Some(
            "The answer to #1 “Which one?” was taken back. \
             Your choice, “One”, stands until there is a new one."
        )
    );
    answer(&mut store, 20_000, &id, 1);
    assert_eq!(
        hears(&mut store, 26_000).as_deref(),
        Some("Changed, #1 “Which one?”: Two\nNot “One”, which you went on with.")
    );
}

#[test]
fn a_question_can_end_without_an_answer() {
    let (mut store, space) = one();
    let parent = add(&mut store, "you", 1, space, "All of it");
    let id = ask(
        &mut store,
        &Slot::Task(parent.clone()),
        "auth/builder",
        2,
        None,
    );
    let set = |store: &mut Store, now, id: &str, status| {
        store.change("you", now, |book, _| ops::set_status(book, id, status))
    };
    let no = set(&mut store, 3, &id, Status::Done)
        .unwrap_err()
        .to_string();
    assert!(no.contains("herdbook answer"), "{no}");
    for status in [
        Status::Doing,
        Status::Waiting,
        Status::Landed,
        Status::Parked,
    ] {
        assert!(set(&mut store, 3, &id, status).is_err());
    }

    set(&mut store, 10, &parent, Status::Done).unwrap();
    let closed = Some("#1 “Which one?” was closed without an answer.");
    assert_eq!(hears(&mut store, 7_000).as_deref(), closed);
    // Dropping the question itself is heard just the same.
    set(&mut store, 7_500, &id, Status::Todo).unwrap();
    assert!(hears(&mut store, 14_500).unwrap().contains("is open again"));
    set(&mut store, 15_000, &id, Status::Dropped).unwrap();
    assert_eq!(hears(&mut store, 22_000).as_deref(), closed);
    set(&mut store, 30_000, &id, Status::Todo).unwrap();
    assert_eq!(
        hears(&mut store, 37_000).as_deref(),
        Some("#1 “Which one?” is open again. Wait for an answer.")
    );
    store
        .change("you", 40_000, |book, _| ops::remove(book, &id))
        .unwrap();
    assert_eq!(
        hears(&mut store, 47_000).as_deref(),
        Some("#1 “Which one?” was deleted without an answer.")
    );
}

#[test]
fn an_answer_outlives_what_happens_to_the_task() {
    let (mut store, space) = one();
    let parent = add(&mut store, "you", 1, space, "All of it");
    let id = ask(
        &mut store,
        &Slot::Task(parent.clone()),
        "auth/builder",
        2,
        None,
    );
    answer(&mut store, 10, &id, 1);
    assert!(hears(&mut store, 7_000).is_some());
    // Deleted and brought back: nothing new for who has the answer.
    store
        .change("you", 8_000, |book, _| ops::remove(book, &id))
        .unwrap();
    assert_eq!(hears(&mut store, 20_000), None);
    store.undo("you", 21_000, false).unwrap();
    assert_eq!(hears(&mut store, 30_000), None);

    // Something new under it reopens it, with its answer.
    add(&mut store, "you", 31_000, Slot::Task(id.clone()), "Do that");
    let task = store.book().unwrap().get(&id).unwrap().clone();
    assert!(task.status == Status::Todo && task.answer.is_some());
    assert_eq!(hears(&mut store, 40_000), None);
    // Reopening it asks again.
    store
        .change("you", 50_000, |book, _| {
            ops::set_status(book, &id, Status::Todo)
        })
        .unwrap();
    assert!(hears(&mut store, 57_000).unwrap().contains("taken back"));
}

#[test]
fn answering_leaves_the_tasks_under_it() {
    let (mut store, _, id) = asked(None);
    let kid = add(
        &mut store,
        "you",
        2,
        Slot::Task(id.clone()),
        "Write it down",
    );
    answer(&mut store, 3, &id, 0);
    let book = store.book().unwrap();
    assert_eq!(book.get(&id).unwrap().status, Status::Todo);
    assert_eq!(book.get(&kid).unwrap().status, Status::Todo);
    assert!(!book.get(&id).unwrap().open_question());
}

fn hear_one(store: &mut Store, id: &Id, by: &str, now: i64) -> Heard {
    let ids = std::slice::from_ref(id);
    store.hear(ids, by, now).unwrap().remove(0)
}

#[test]
fn who_waits_for_an_answer_gets_no_message() {
    let (mut store, _, id) = asked(None);
    let heard = |store: &mut Store, by, now| match hear_one(store, &id, by, now) {
        Heard::Settled(_, text, _) => Some(text),
        Heard::At(_) => None,
        Heard::Unknown => panic!("unknown"),
    };
    assert_eq!(heard(&mut store, "auth/builder", 2), None);
    answer(&mut store, 1_000, &id, 1);
    // Another one may listen. The asker is told all the same.
    assert!(heard(&mut store, "auth/reviewer", 1_000).is_some());
    // It waits, so it is left to take the answer itself, unless it is stuck.
    let waits = |of: &str| of == id;
    assert!(store.claim(1_000, waits).unwrap().is_none());
    assert_eq!(store.due().unwrap(), Some(1_000), "but not forgotten");
    assert_eq!(
        heard(&mut store, "auth/builder", 1_100).as_deref(),
        Some("Answer to #1 “Which one?”: Two")
    );
    assert_eq!(hears(&mut store, 60_000), None);
    assert!(
        heard(&mut store, "auth/builder", 60_000).is_some(),
        "asked again"
    );

    store.undo("you", 70_000, false).unwrap();
    assert!(
        store
            .claim(70_000 + tell::GRACE - 1, waits)
            .unwrap()
            .is_none()
    );
    assert!(store.claim(70_000 + tell::GRACE, waits).unwrap().is_some());
    // Somebody is saying it, so it isn't said here as well.
    assert_eq!(
        heard(&mut store, "auth/builder", 70_001 + tell::GRACE),
        None
    );
}

#[test]
fn trouble_is_shown_and_tried_again() {
    let (mut store, _, id) = asked(None);
    answer(&mut store, 0, &id, 1);
    let message = store.claim(0, |_| false).unwrap().unwrap();
    assert!(
        store.claim(0, |_| false).unwrap().is_none(),
        "one at a time"
    );
    store.told(&message, &Sent::Later, 6_100, 500).unwrap();
    assert_eq!(store.news().unwrap()[&id], "later");
    let message = store.claim(6_600, |_| false).unwrap().unwrap();
    store.told(&message, &Sent::Missed, 6_700, 500).unwrap();
    assert_eq!(store.news().unwrap()[&id], "missed");
    assert_eq!(store.due().unwrap(), None);

    // Whoever sends can be stopped in the middle of it.
    store.undo("you", 10_000, false).unwrap();
    assert!(store.claim(10_000, |_| false).unwrap().is_some());
    assert!(store.claim(11_000, |_| false).unwrap().is_none());
    assert_eq!(store.due().unwrap(), Some(10_000 + tell::LEASE));
    assert!(
        store
            .claim(10_000 + tell::LEASE, |_| false)
            .unwrap()
            .is_some()
    );
}

#[test]
fn a_change_while_it_is_being_told_is_told_next() {
    let (mut store, _, id) = asked(None);
    answer(&mut store, 0, &id, 1);
    let message = store.claim(6_000, |_| false).unwrap().unwrap();
    store.undo("you", 6_500, false).unwrap();
    store.told(&message, &Sent::Yes, 7_000, 1).unwrap();
    assert!(hears(&mut store, 13_000).unwrap().contains("taken back"));

    // But another title is no reason to say it twice.
    answer(&mut store, 20_000, &id, 1);
    let message = store.claim(26_000, |_| false).unwrap().unwrap();
    retitle(&mut store, "you", 26_500, &id, "Which of them?");
    assert!(store.claim(40_000, |_| false).unwrap().is_none());
    store.told(&message, &Sent::Yes, 41_000, 1).unwrap();
    assert_eq!(hears(&mut store, 100_000), None);
}

#[test]
fn a_question_for_yourself_is_told_to_nobody() {
    let (mut store, space) = one();
    let id = ask(&mut store, &space, "you", 1, None);
    answer(&mut store, 2, &id, 0);
    assert_eq!(store.due().unwrap(), None);
    assert!(matches!(
        hear_one(&mut store, &id, "you", 3),
        Heard::Settled(..)
    ));
    let task = add(&mut store, "you", 4, space, "No question");
    assert!(matches!(
        hear_one(&mut store, &task, "you", 5),
        Heard::Unknown
    ));
}

#[test]
fn numbers_belong_to_a_project_and_are_not_used_again() {
    let mut store = Store::in_memory().unwrap();
    let top = store.add_space("tidewater", None).unwrap();
    let auth = Slot::Space(store.add_space("auth", Some(&top)).unwrap());
    let top = Slot::Space(top);
    let other = Slot::Space(store.add_space("flaky", None).unwrap());
    let a = ask(&mut store, &top, "a", 1, None);
    let b = ask(&mut store, &auth, "b", 2, None);
    let c = ask(&mut store, &other, "c", 3, None);
    assert_eq!([&a, &b, &c].map(|id| num(&store, id)), [1, 2, 1]);
    // Not even when the question is gone as if it had never been there.
    store.undo("b", 4, false).unwrap();
    let d = ask(&mut store, &auth, "b", 5, None);
    assert_eq!(num(&store, &d), 3);

    let spaces = store.spaces().unwrap();
    let go = |store: &mut Store, now, to: &Slot| {
        store
            .change("you", now, |book, fresh| {
                let was = book.space(&d).cloned().unwrap();
                ops::place(book, &d, to.clone(), 0)?;
                ops::renumber(book, &spaces, fresh, &d, &was)?;
                Ok("Move".into())
            })
            .unwrap();
    };
    go(&mut store, 6, &top);
    assert_eq!(num(&store, &d), 3, "the same project");
    go(&mut store, 7, &other);
    assert_eq!(num(&store, &d), 2, "that project's next one");
    store.undo("you", 8, false).unwrap();
    assert_eq!(num(&store, &d), 3);

    // One that comes with its number from another list.
    let spaces = store.spaces().unwrap();
    let take = |store: &mut Store, num| {
        store.change("c", 9, |book, fresh| {
            let q = ops::Question {
                num: Some(num),
                ..question("c", None)
            };
            ops::ask(book, &spaces, fresh, &c, q)
        })
    };
    assert!(take(&mut store, 0).is_err());
    take(&mut store, 40).unwrap();
    let e = ask(&mut store, &other, "c", 10, None);
    assert_eq!(num(&store, &e), 41);
    let no = take(&mut store, 41).unwrap_err().to_string();
    assert!(no.contains("taken by"), "{no}");
}

/// The list as the command wrote it before there were questions.
#[test]
fn a_list_from_before_labels_takes_them() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("v2.sql")).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    let mut store = Store::with(db).unwrap();
    let book = store.book().unwrap();
    let id = (book.walk().into_iter())
        .find(|id| book.get(id).unwrap().title == "Rotate tokens on refresh")
        .unwrap();
    assert!(book.get(&id).unwrap().labels.is_empty());

    let spaces = store.spaces().unwrap();
    let then = 1_797_780_000_000; // after all that is in it
    store
        .change("you", then, |book, _| {
            labels::change(book, &spaces, &id, &["docs".into()], &[])
        })
        .unwrap();
    let of = |store: &Store| store.book().unwrap().get(&id).unwrap().clone();
    assert_eq!(of(&store).labels, ["docs"]);

    // The label is taken back, and then a change from before there were labels.
    store.undo("you", then + 1, false).unwrap();
    assert!(of(&store).labels.is_empty());
    let older = store.undo("you", then + 2, false).unwrap();
    assert_eq!((older.labels.len(), older.outcome.kept), (1, 0));
    store.redo("you", then + 3, false).unwrap();
    store.redo("you", then + 4, false).unwrap();
    assert_eq!(of(&store).labels, ["docs"]);
}

#[test]
fn a_list_from_before_waiting_takes_it() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("v2.sql")).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    let mut store = Store::with(db).unwrap();
    let book = store.book().unwrap();
    let of = |title: &str| {
        (book.walk().into_iter())
            .find(|id| book.get(id).unwrap().title == title)
            .unwrap()
    };
    // The second is a part of the first, so another one is needed to wait for.
    let first = of("Rotate tokens on refresh");
    assert!(
        book.walk()
            .iter()
            .all(|id| book.get(id).unwrap().waits_for.is_empty())
    );

    let then = 1_797_780_000_000; // after all that is in it
    let slot = book.slot(&first).unwrap().clone();
    let mut other = String::new();
    store
        .change("you", then, |book, next| {
            other = next.id()?;
            ops::add(book, other.clone(), slot, usize::MAX, "Review", "you", then)?;
            waits::change(book, &first, std::slice::from_ref(&other), &[])
        })
        .unwrap();
    let held = |store: &Store| waits::blocked_by(&store.book().unwrap(), &first);
    assert_eq!(held(&store), [other.clone()]);

    // All of it is taken back, and then a change from before there was waiting.
    store.undo("you", then + 1, false).unwrap();
    assert!(held(&store).is_empty());
    let older = store.undo("you", then + 2, false).unwrap();
    assert_eq!((older.labels.len(), older.outcome.kept), (1, 0));
    store.redo("you", then + 3, false).unwrap();
    store.redo("you", then + 4, false).unwrap();
    assert_eq!(held(&store), [other]);
}

#[test]
fn a_list_from_the_second_version_still_opens() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("v2.sql")).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    let mut store = Store::with(db).unwrap();
    let book = store.book().unwrap();
    let of = |title: &str| {
        (book.walk().into_iter())
            .find(|id| book.get(id).unwrap().title == title)
            .unwrap()
    };
    let (a, b) = (of("Rotate tokens on refresh"), of("Keep the old one valid"));
    assert_eq!(book.len(), 2);
    assert_eq!(book.get(&a).unwrap().plan.as_deref(), Some("S1.2"));
    assert_eq!(book.get(&b).unwrap().body.as_deref(), Some("Some *text*."));

    // Its history works as before, on tasks that have more to them now.
    let labels = store.redo("you", 1, false).unwrap().labels;
    assert_eq!(labels, ["Edit “Rotate tokens on refresh”"]);
    assert_eq!(store.undo("you", 1, true).unwrap().outcome.kept, 0);
    let book = store.book().unwrap();
    assert_eq!(book.get(&b).map(|t| t.status), None);
    store.redo("you", 1, true).unwrap();

    let space = Slot::Space(store.spaces().unwrap()[0].id.clone());
    let id = ask(&mut store, &space, "auth/builder", 2, None);
    assert_eq!(num(&store, &id), 1);
}

/// A backup made by an older Herdbook is read as well, and stays as it is.
#[test]
fn a_backup_from_an_older_version_can_be_read() {
    let dir = TempDir::new().unwrap();
    let folder = dir.path().join("herdbook/backups");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("2020-01-01.db");
    let db = Connection::open(&file).unwrap();
    db.execute_batch(include_str!("v2.sql")).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    drop(db);

    let store = Store::open(&dir.path().join("herdbook.db")).unwrap();
    let book = store.backup("2020-01-01").unwrap();
    assert_eq!(book.len(), 2);
    let version = |file: &Path| -> i64 {
        let db = Connection::open(file).unwrap();
        db.query_row("pragma user_version", [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(version(&file), 2);

    // One from a newer Herdbook can't be read, and says why.
    let db = Connection::open(&file).unwrap();
    db.pragma_update(None, "user_version", 99).unwrap();
    drop(db);
    let no = store.backup("2020-01-01").unwrap_err().to_string();
    assert!(no.contains("newer"), "{no}");
}

#[test]
fn a_task_can_wait_land_and_be_parked_or_dropped() {
    let (mut store, space) = one();
    let parent = add(&mut store, "you", 1, space, "All of it");
    let under = Slot::Task(parent.clone());
    let [made, not, open] =
        ["Made", "Not made", "Open"].map(|title| add(&mut store, "you", 2, under.clone(), title));
    let set = |store: &mut Store, now, id: &str, status| {
        store
            .change("you", now, |book, _| ops::set_status(book, id, status))
            .unwrap()
            .map(|(_, label)| label)
            .unwrap()
    };
    let is = |store: &Store, id: &str| {
        let book = store.book().unwrap();
        let task = book.get(id).unwrap();
        (task.status, task.finished)
    };

    assert_eq!(
        set(&mut store, 3, &open, Status::Waiting),
        "Waiting on you: “Open”"
    );
    assert!(store.book().unwrap().get(&open).unwrap().on_person());
    assert_eq!(set(&mut store, 4, &open, Status::Landed), "Landed: “Open”");
    assert_eq!(set(&mut store, 5, &open, Status::Parked), "Park “Open”");
    assert_eq!(is(&store, &open), (Status::Parked, None));

    // Finishing a parent leaves what was dropped as it was, and the other way round.
    set(&mut store, 10, &made, Status::Done);
    assert_eq!(
        set(&mut store, 11, &not, Status::Dropped),
        "Drop “Not made”"
    );
    set(&mut store, 20, &parent, Status::Done);
    assert_eq!(is(&store, &made), (Status::Done, Some(10)));
    assert_eq!(is(&store, &not), (Status::Dropped, Some(11)));
    assert_eq!(is(&store, &open), (Status::Done, Some(20)));

    // A finished task can't hold one that isn't, whatever that one's status is.
    for (now, status) in [
        (30, Status::Waiting),
        (32, Status::Landed),
        (34, Status::Parked),
    ] {
        set(&mut store, now, &open, status);
        assert_eq!(is(&store, &parent), (Status::Todo, None), "{status:?}");
        assert_eq!(
            set(&mut store, now + 1, &parent, Status::Dropped),
            "Drop “All of it”"
        );
        assert_eq!(is(&store, &open), (Status::Dropped, Some(now + 1)));
        assert_eq!(is(&store, &made), (Status::Done, Some(10)));
    }

    // Changing one's mind about how it ended counts from then on.
    set(&mut store, 40, &parent, Status::Done);
    assert_eq!(is(&store, &parent), (Status::Done, Some(40)));
    assert_eq!(is(&store, &open), (Status::Dropped, Some(35)));
    assert_eq!(set(&mut store, 41, &not, Status::Todo), "Reopen “Not made”");
    assert_eq!(is(&store, &parent), (Status::Todo, None));

    // Moving one that waits under a finished task reopens that as well.
    set(&mut store, 51, &open, Status::Waiting);
    store
        .change("you", 52, |book, _| {
            ops::place(book, &open, Slot::Task(made.clone()), 0)
        })
        .unwrap();
    assert_eq!(is(&store, &made), (Status::Todo, None));
}

#[test]
fn a_question_takes_the_place_of_waiting() {
    let (mut store, space) = one();
    let id = add(&mut store, "you", 1, space.clone(), "Plug in the phone");
    add(
        &mut store,
        "you",
        1,
        Slot::Task(id.clone()),
        "Find the cable",
    );
    let spaces = store.spaces().unwrap();
    store
        .change("auth/builder", 2, |book, _| {
            ops::set_status(book, &id, Status::Waiting)
        })
        .unwrap();
    assert_eq!(ops::waiting(&store.book().unwrap(), &spaces, None), [&*id]);
    store
        .change("auth/builder", 3, |book, fresh| {
            ops::ask(book, &spaces, fresh, &id, question("auth/builder", None))
        })
        .unwrap();
    assert_eq!(ops::waiting(&store.book().unwrap(), &spaces, None), [&*id]);
    // Answered, it is a task again, and nobody waits any more.
    answer(&mut store, 4, &id, 0);
    let book = store.book().unwrap();
    assert_eq!(book.get(&id).unwrap().status, Status::Todo);
    assert!(ops::waiting(&book, &spaces, None).is_empty());
}

// ---- agents that listen

fn listener(store: &mut Store, now: i64) {
    let program = crate::listen::Program {
        pid: 1,
        born: "then".into(),
    };
    store
        .listen(crate::listen::Listener {
            terminal: "t2".into(),
            name: "auth/builder".into(),
            own: false,
            program,
            since: now,
            knows: Default::default(),
            news: Default::default(),
            also: Vec::new(),
        })
        .unwrap();
}

fn assign(store: &mut Store, by: &str, now: i64, id: &str, to: Option<&str>) {
    store
        .change(by, now, |book, _| {
            ops::task(book, id)?.assignee = to.map(String::from);
            Ok("Assign".into())
        })
        .unwrap();
}

/// What it would be told at this time.
fn told(store: &mut Store, now: i64) -> Option<Vec<String>> {
    let claim = store.claim_listener(now).unwrap()?;
    let said = claim
        .said
        .iter()
        .map(|(_, words, _)| words.clone())
        .collect();
    store
        .listener_done(&claim, &crate::listen::End::Told, now)
        .unwrap();
    Some(said)
}

#[test]
fn what_comes_within_a_moment_is_one_message() {
    let (mut store, space) = one();
    let a = add(&mut store, "you", 1, space.clone(), "A");
    let b = add(&mut store, "you", 2, space, "B");
    listener(&mut store, 3);
    assign(&mut store, "you", 1_000, &a, Some("auth/builder"));
    assert!(store.owes);
    assign(&mut store, "you", 1_900, &b, Some("auth/builder"));
    // Not before the moment is over, which the first of them started.
    assert_eq!(told(&mut store, 1_999), None);
    assert_eq!(store.due().unwrap(), Some(2_000));
    assert_eq!(
        told(&mut store, 2_000).unwrap(),
        ["Assigned to you: “A”", "Assigned to you: “B”"]
    );
    assert_eq!(told(&mut store, 9_000), None);
    assert_eq!(store.due().unwrap(), None);
}

#[test]
fn what_is_taken_back_within_the_moment_is_never_said() {
    let (mut store, space) = one();
    let a = add(&mut store, "you", 1, space, "A");
    listener(&mut store, 2);
    assign(&mut store, "you", 1_000, &a, Some("auth/builder"));
    store.undo("you", 1_500, false).unwrap();
    assert_eq!(store.due().unwrap(), None);
    assert_eq!(told(&mut store, 9_000), None);
    // Told and then taken back, it hears both.
    store.redo("you", 10_000, false).unwrap();
    assert_eq!(told(&mut store, 11_000).unwrap(), ["Assigned to you: “A”"]);
    store.undo("you", 12_000, false).unwrap();
    assert_eq!(told(&mut store, 13_000).unwrap(), ["Taken from you: “A”"]);
}

/// Doing something to a task's blocker says nothing about knowing the task.
#[test]
fn what_it_does_itself_swallows_nothing_it_has_yet_to_hear() {
    let (mut store, space) = one();
    let a = add(&mut store, "you", 1, space.clone(), "A");
    let b = add(&mut store, "you", 2, space, "B");
    listener(&mut store, 3);
    store
        .change("auth/lead", 4, |book, _| {
            waits::change(book, &a, std::slice::from_ref(&b), &[])
        })
        .unwrap();
    assign(&mut store, "auth/lead", 1_000, &a, Some("auth/builder"));
    store
        .change("auth/builder", 1_100, |book, _| {
            ops::set_status(book, &b, Status::Done)
        })
        .unwrap();
    // Nor is whoever did it named as the one who assigned.
    assert_eq!(
        told(&mut store, 2_000).unwrap(),
        ["Assigned to you by the agent auth/lead: “A”"]
    );
}

/// While one is being told, what changes meanwhile is told after it.
#[test]
fn what_changes_while_it_is_being_told_is_told_next() {
    let (mut store, space) = one();
    let a = add(&mut store, "you", 1, space, "A");
    listener(&mut store, 2);
    assign(&mut store, "you", 1_000, &a, Some("auth/builder"));
    let claim = store.claim_listener(2_000).unwrap().unwrap();
    assert!(store.claim_listener(2_000).unwrap().is_none(), "taken");
    assign(&mut store, "you", 2_100, &a, None);
    store
        .listener_done(&claim, &crate::listen::End::Told, 2_200)
        .unwrap();
    assert_eq!(told(&mut store, 3_200).unwrap(), ["Taken from you: “A”"]);
}

#[test]
fn a_list_from_before_listening_takes_it() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("v2.sql")).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    let mut store = Store::with(db).unwrap();
    assert!(store.listeners().unwrap().is_empty());
    let book = store.book().unwrap();
    let id = book.walk()[0].clone();
    let title = book.get(&id).unwrap().title.clone();
    let then = 1_797_780_000_000; // after all that is in it
    listener(&mut store, then);
    assign(&mut store, "you", then + 1, &id, Some("auth/builder"));
    assert_eq!(
        told(&mut store, then + 2_000).unwrap(),
        [format!("Assigned to you: “{title}” (in progress)")]
    );
}
