use super::*;
use crate::ops;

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
        let made = self.store.change(by, now, |book, next| {
            let all = book.walk();
            let some = |dice: &mut Dice| all.get(dice.roll(all.len().max(1))).cloned();
            let Some(id) = some(dice) else {
                return ops::add(book, next()?, space, usize::MAX, "First", by, now);
            };
            let slot = match some(dice) {
                Some(id) if dice.roll(4) > 0 => Slot::Task(id),
                _ => space,
            };
            match dice.roll(kinds) {
                0 | 1 => ops::add(
                    book,
                    next()?,
                    slot,
                    usize::MAX,
                    &format!("Task {now}"),
                    by,
                    now,
                ),
                2 => ops::set_status(book, &id, Status::Done),
                3 => ops::set_status(book, &id, Status::Doing),
                4 => ops::set_status(book, &id, Status::Todo),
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
                    ops::place(book, &id, slot, index)
                }
                10 => ops::remove(book, &id),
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
        for _ in 0..80 {
            let changed = match dice.roll(8) {
                0 => desk.pluck("you", &mut dice),
                _ => desk.act("you", &mut dice, 12).is_some(),
            };
            if changed {
                past.push(desk.book());
            }
        }
        changes += past.len() - 1;
        for (i, was) in past.iter().enumerate().rev().skip(1) {
            let done = desk.store.undo("you", false).unwrap();
            assert_eq!(done.outcome.kept, 0, "session {seed}, undo to {i}");
            assert_eq!(&desk.book(), was, "session {seed}, undo to {i}");
        }
        assert!(desk.store.undo("you", false).unwrap().labels.is_empty());
        for (i, was) in past.iter().enumerate().skip(1) {
            desk.store.redo("you", false).unwrap();
            assert_eq!(&desk.book(), was, "session {seed}, redo to {i}");
        }
        assert!(desk.store.redo("you", false).unwrap().labels.is_empty());
        // The whole session had no pause, so it is one run.
        desk.store.undo("you", true).unwrap();
        assert_eq!(desk.book(), past[0], "session {seed}, all at once");
        desk.store.redo("you", true).unwrap();
        assert_eq!(Some(&desk.book()), past.last(), "session {seed}, and back");
    }
    assert!(changes > 3_000, "{changes}");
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
                desk.act("you", &mut dice, 12);
            }
            if dice.roll(9) == 0 {
                desk.store.undo("you", dice.roll(2) == 0).unwrap();
            }
            if dice.roll(9) == 0 {
                desk.store.redo("you", false).unwrap();
            }
            if dice.roll(9) == 0 {
                desk.pluck("you", &mut dice);
            }
        }
        while !desk.store.undo("you", false).unwrap().labels.is_empty() {}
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
            let id = next()?;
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
    let done = store.undo("you", false).unwrap();
    assert_eq!(done.outcome, Outcome { did: 0, kept: 1 });
    assert_eq!(store.book().unwrap().get(&id).unwrap().title, "Theirs");
}

#[test]
fn undoing_a_task_keeps_what_an_agent_put_under_it() {
    let (mut store, space) = one();
    let mine = add(&mut store, "you", 1, space.clone(), "Mine");
    let theirs = add(&mut store, "agent", 2, Slot::Task(mine.clone()), "Theirs");
    store.undo("you", false).unwrap();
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
    store.undo("you", false).unwrap();
    let book = store.book().unwrap();
    assert_eq!(book.walk().len(), 2);
    assert_eq!(book.slot(&a), Some(&space));
}

#[test]
fn a_new_change_ends_redo_but_loses_nothing() {
    let (mut store, space) = one();
    let first = add(&mut store, "you", 1, space.clone(), "First");
    store.undo("you", false).unwrap();
    add(&mut store, "you", 2, space, "Second");
    assert!(store.redo("you", false).unwrap().labels.is_empty());
    assert!(!store.history().unwrap()[1].on);
    store.pluck("you", 3, 1, true).unwrap();
    assert!(store.book().unwrap().get(&first).is_some());
    assert!(store.history().unwrap().iter().all(|e| e.on));
    store.undo("you", false).unwrap();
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
    assert!(store.undo("agent", false).unwrap().labels.is_empty());
    store.undo("you", false).unwrap();
    assert!(store.book().unwrap().get(&id).is_some());
    assert!(
        store.history().unwrap()[1].on,
        "the history agrees with the list"
    );
    // And the agent can undo it again.
    store.undo("agent", false).unwrap();
    assert!(store.book().unwrap().get(&id).is_none());
}

#[test]
fn a_run_ends_at_a_pause() {
    let (mut store, space) = one();
    for at in [0, 20_000, 25_000, 33_000] {
        add(&mut store, "you", at, space.clone(), "Task");
    }
    assert_eq!(store.undo("you", true).unwrap().labels.len(), 3);
    assert_eq!(store.book().unwrap().len(), 1);
    assert_eq!(store.redo("you", true).unwrap().labels.len(), 3);
    assert_eq!(store.book().unwrap().len(), 4);
}

#[test]
fn ids_are_short_and_never_repeat() {
    let ids: std::collections::HashSet<_> = (0..20_000).map(encode).collect();
    assert_eq!(ids.len(), 20_000);
    assert_eq!(encode(7_999).len(), 3);
    assert_eq!(encode(8_000).len(), 4);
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
        store.redo("you", false).unwrap().labels,
        ["Add “Undone again”"]
    );
    assert_eq!(store.undo("you", false).unwrap().outcome.kept, 0);
    store.pluck("you", 1, 12, false).unwrap();
    assert_eq!(
        store.book().unwrap().get("bsm").unwrap().title,
        "Not needed"
    );
    store.undo("you", false).unwrap();
    assert_eq!(store.book().unwrap(), book);

    // Then everything, down to an empty list, and all the way back.
    store.undo("auth/builder", true).unwrap();
    store.undo("you", true).unwrap();
    assert_eq!(store.book().unwrap().len(), 0);
    store.redo("you", true).unwrap();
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
    store.undo("you", false).unwrap();
    assert_eq!(store.book().unwrap().get(&a).unwrap().plan, None);
}
