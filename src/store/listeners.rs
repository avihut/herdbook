//! Who listens for its tasks, and what each was told, see [`crate::listen`]. It
//! is beside the list and not in it, so neither undo nor a backup changes it.

use super::{Result, Store, load};
use crate::book::Book;
use crate::herdr;
use crate::listen::{self, Claim, End, Listener, MOMENT, Names, Program};
use crate::tell::{LEASE, RETRY};
use rusqlite::{Connection, Row, Transaction, params};

fn row(r: &Row) -> Result<Listener> {
    Ok(Listener {
        terminal: r.get("terminal")?,
        name: r.get("name")?,
        also: serde_json::from_str(&r.get::<_, String>("also")?)?,
        own: r.get("own")?,
        program: Program {
            pid: r.get("pid")?,
            born: r.get("born")?,
        },
        since: r.get("since")?,
        knows: serde_json::from_str(&r.get::<_, String>("knows")?)?,
        news: serde_json::from_str(&r.get::<_, String>("news")?)?,
    })
}

fn read(db: &Connection) -> Result<Vec<Listener>> {
    let mut q = db.prepare_cached("select * from listener order by name, terminal")?;
    let mut rows = q.query([])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        out.push(row(r)?);
    }
    Ok(out)
}

/// What it goes by, knows and hasn't heard, and when to tell it.
fn write(db: &Connection, one: &Listener, due: Option<i64>) -> Result<()> {
    db.execute(
        "update listener set name = ?, also = ?, knows = ?, news = ?, due = ? where terminal = ?",
        params![
            one.name,
            serde_json::to_string(&one.also)?,
            serde_json::to_string(&one.knows)?,
            serde_json::to_string(&one.news)?,
            due,
            one.terminal
        ],
    )?;
    Ok(())
}

/// How it is by now. None if it has stopped, or another one took its place.
fn again(db: &Connection, one: &Listener) -> Result<Option<Listener>> {
    let same = |now: &Listener| now.terminal == one.terminal && now.since == one.since;
    Ok(read(db)?.into_iter().find(same))
}

fn due(db: &Connection, terminal: &str) -> Result<Option<i64>> {
    let mut q = db.prepare_cached("select due from listener where terminal = ?")?;
    Ok(q.query_row([terminal], |r| r.get(0))?)
}

/// Compares each listener's tasks before and after a change, and sets when to
/// tell it. Says whether there is anything to tell.
pub(super) fn owe(
    tx: &Transaction,
    before: &Book,
    after: &Book,
    by: &str,
    now: i64,
) -> Result<bool> {
    let all = read(tx)?;
    if all.is_empty() {
        return Ok(false);
    }
    // What it did from its own terminal it knows, under whatever name. The
    // panel says "you", and may have a terminal of its starter's around.
    let from = herdr::terminal().filter(|_| by != "you");
    let strangers = listen::strangers(before, after, &all);
    let mut owes = false;
    for mut one in all {
        let itself = one.name == by || from.as_ref() == Some(&one.terminal);
        let noted = one.note(before, after, by, itself);
        // They may be for this one, if it has been renamed: whoever sends asks
        // Herdr, and forgets them if they aren't.
        let look = !one.own && !itself && !strangers.is_empty();
        if !noted && !look {
            continue;
        }
        if look {
            let by = strangers.iter().map(|id| (id.clone(), by.to_string()));
            one.news.extend(by);
        }
        let unsaid = look || !one.unsaid(after).is_empty();
        let due = match unsaid {
            // The first change it hasn't heard of says when.
            true => Some(due(tx, &one.terminal)?.unwrap_or(now + MOMENT)),
            false => None,
        };
        write(tx, &one, due)?;
        owes |= unsaid;
    }
    Ok(owes)
}

impl Store {
    pub fn listeners(&self) -> Result<Vec<Listener>> {
        read(&self.db)
    }

    /// From now on this one hears about its tasks. What is its by now it knows.
    pub fn listen(&mut self, mut one: Listener) -> Result<()> {
        let tx = self.write()?;
        one.knows_all(&load(&tx)?);
        tx.execute(
            "insert or replace into listener (terminal, name, also, own, pid, born, since, knows, news)
             values (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                one.terminal,
                one.name,
                serde_json::to_string(&one.also)?,
                one.own,
                one.program.pid,
                one.program.born,
                one.since,
                serde_json::to_string(&one.knows)?,
                serde_json::to_string(&one.news)?,
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// This one goes by other names now.
    pub fn rename_listener(&mut self, one: &Listener, names: Names, now: i64) -> Result<()> {
        let tx = self.write()?;
        if let Some(mut one) = again(&tx, one)? {
            let book = load(&tx)?;
            one.rename(&book, names);
            let unsaid = !one.unsaid(&book).is_empty();
            write(&tx, &one, unsaid.then_some(now))?;
            tx.commit()?;
            self.owes |= unsaid;
        }
        Ok(())
    }

    /// Says whether it did listen. With `since`, only that one: not one that
    /// took its place meanwhile.
    pub fn unlisten(&mut self, terminal: &str, since: Option<i64>) -> Result<bool> {
        let all = self.db.execute(
            "delete from listener where terminal = ?1 and (?2 is null or since = ?2)",
            params![terminal, since],
        )?;
        Ok(all > 0)
    }

    /// Takes the next one that has to be told something. Until it has been,
    /// nobody else tells it anything.
    pub fn claim_listener(&mut self, now: i64) -> Result<Option<Claim>> {
        let tx = self.write()?;
        let next = (tx.prepare(
            "select terminal from listener where due <= ?1 and coalesce(busy, 0) <= ?1
             order by due limit 1",
        )?)
        .query_map([now], |r| r.get::<_, String>(0))?
        .next()
        .transpose()?;
        let Some(terminal) = next else {
            return Ok(None);
        };
        tx.execute(
            "update listener set busy = ? where terminal = ?",
            params![now + LEASE, terminal],
        )?;
        let all = read(&tx)?;
        let Some(one) = all.iter().find(|one| one.terminal == terminal).cloned() else {
            return Ok(None);
        };
        let said = one.unsaid(&load(&tx)?);
        tx.commit()?;
        Ok(Some(Claim { one, all, said }))
    }

    /// Notes how that went. What has changed while it was being said is said
    /// next.
    pub fn listener_done(&mut self, claim: &Claim, end: &End, now: i64) -> Result<()> {
        let terminal = &claim.one.terminal;
        if *end == End::Gone {
            self.unlisten(terminal, Some(claim.one.since))?;
            return Ok(());
        }
        let tx = self.write()?;
        tx.execute(
            "update listener set busy = null where terminal = ?",
            [terminal],
        )?;
        let Some(mut one) = again(&tx, &claim.one)? else {
            tx.commit()?;
            return Ok(());
        };
        let book = load(&tx)?;
        let next = match end {
            End::Renamed(names) => {
                one.rename(&book, names.clone());
                (!one.unsaid(&book).is_empty()).then_some(now)
            }
            End::Told => {
                for (id, _, known) in &claim.said {
                    match known {
                        Some(known) => one.knows.insert(id.clone(), known.clone()),
                        None => one.knows.remove(id),
                    };
                    if one.news.get(id) == claim.one.news.get(id) {
                        one.news.remove(id);
                    }
                }
                (!one.unsaid(&book).is_empty()).then_some(now + MOMENT)
            }
            End::Later => Some(now + RETRY),
            End::Nothing | End::Gone => None,
        };
        if next.is_none() {
            // What was given to a name that turned out not to be its.
            let unsaid = one.unsaid(&book);
            (one.news).retain(|id, _| unsaid.iter().any(|(other, ..)| other == id));
        }
        write(&tx, &one, next)?;
        tx.commit()?;
        Ok(())
    }
}
