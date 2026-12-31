//! Commands take turns at the files they share. One that is stopped while it has
//! its turn, say with `ctrl-z`, mustn't hold up all the others. So nobody waits
//! for long.

use std::fs::{File, TryLockError};
use std::io::{Error, ErrorKind, Result};
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(1);
const STEP: Duration = Duration::from_millis(10);

/// The turn at `lock`, until the file is dropped. Fails if somebody else still
/// has it after a second.
pub fn take(lock: &Path) -> Result<File> {
    let file = File::create(lock)?;
    let patience = patience();
    let since = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if since.elapsed() < patience => sleep(STEP),
            Err(TryLockError::WouldBlock) => {
                let why = "another command is still at it after a second";
                return Err(Error::new(ErrorKind::TimedOut, why));
            }
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
}

/// A test that holds a turn, or starts many commands at once, says to wait
/// longer. Only a debug build listens.
fn patience() -> Duration {
    let said = std::env::var("HERDBOOK_TURN_MS").ok();
    let ms = said.filter(|_| cfg!(debug_assertions));
    ms.and_then(|ms| ms.parse().ok())
        .map_or(PATIENCE, Duration::from_millis)
}
