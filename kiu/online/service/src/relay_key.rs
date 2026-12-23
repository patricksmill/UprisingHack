//! The key the relay shows, in a file both can read. A new one can take its place
//! while they run: the old one stays good for a while in a file beside it.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::secret;

/// how often to look at the files, at most
const LOOK_AGAIN_MS: i64 = 1000;

fn previous(path: &Path) -> PathBuf {
    path.with_extension("previous")
}

fn could_not(what: &str, path: &Path) -> impl Fn(std::io::Error) -> String {
    let text = format!("could not {what} {}", path.display());
    move |error| format!("{text}, {error}")
}

/// Writes a file only its owner can read, and nothing if there is one.
pub(crate) fn write_new(path: &Path, text: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

fn make_key() -> Result<String, String> {
    secret::token("kiuk_").map_err(|_| "no randomness".into())
}

struct Known {
    current: String,
    /// and until when
    previous: Option<(String, i64)>,
    looked: i64,
}

/// Hashes of the keys that are good now.
pub struct RelayKeys {
    path: PathBuf,
    known: Mutex<Known>,
}

fn read(path: &Path) -> Result<Known, String> {
    let current = std::fs::read_to_string(path).map_err(could_not("read", path))?;
    let current = current.trim();
    if current.len() < 32 {
        return Err(format!("{} holds no key", path.display()));
    }
    let old = std::fs::read_to_string(previous(path)).ok();
    let old = old.as_deref().and_then(|text| text.trim().split_once(' '));
    Ok(Known {
        current: secret::hash(current),
        previous: old.and_then(|(key, until)| Some((secret::hash(key), until.parse().ok()?))),
        looked: i64::MIN,
    })
}

impl RelayKeys {
    /// Makes a key the first time.
    pub fn open(path: &Path) -> Result<RelayKeys, String> {
        match write_new(path, &make_key()?) {
            Err(error) if error.kind() != ErrorKind::AlreadyExists => {
                return Err(could_not("make", path)(error));
            }
            _ => {}
        }
        Ok(RelayKeys {
            path: path.into(),
            known: Mutex::new(read(path)?),
        })
    }

    /// Whether this is the relay's key, or was until a moment ago.
    pub fn accepts(&self, key: &str, now: i64) -> bool {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if now >= known.looked.saturating_add(LOOK_AGAIN_MS) || now < known.looked {
            match read(&self.path) {
                Ok(read) => *known = read,
                Err(error) => log::warn!("keeping the relay's key as it was, {error}"),
            }
            known.looked = now;
        }
        // hashes are compared, so the time it takes tells nothing about the key
        let key = secret::hash(key);
        let old = known.previous.as_ref();
        key == known.current || old.is_some_and(|(old, until)| key == *old && now < *until)
    }
}

/// Puts a new key in the place of the one there. The old one is good for `keep_ms`.
pub fn rotate(path: &Path, keep_ms: i64, now: i64) -> Result<(), String> {
    let old = std::fs::read_to_string(path).map_err(could_not("read", path))?;
    let (beside, old_path) = (path.with_extension("new"), previous(path));
    for leftover in [&beside, &old_path] {
        match std::fs::remove_file(leftover) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                return Err(could_not("replace", leftover)(error));
            }
            _ => {}
        }
    }
    if keep_ms > 0 {
        let text = format!("{} {}", old.trim(), now + keep_ms);
        write_new(&old_path, &text).map_err(could_not("write", &old_path))?;
    }
    write_new(&beside, &make_key()?).map_err(could_not("write", &beside))?;
    std::fs::rename(&beside, path).map_err(could_not("replace", path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_key_is_good_until_its_time() {
        let folder = std::env::temp_dir().join(format!("uprising-key-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("relay.key");
        let key = || std::fs::read_to_string(&path).unwrap();
        let keys = RelayKeys::open(&path).unwrap();
        let first = key();
        assert!(keys.accepts(&first, 0));
        assert!(!keys.accepts("kiuk_made-up", 0));
        // opening it again keeps it
        assert!(RelayKeys::open(&path).unwrap().accepts(&first, 0));

        rotate(&path, 5000, 2000).unwrap();
        let second = key();
        assert_ne!(first, second);
        assert!(keys.accepts(&second, 2000));
        assert!(keys.accepts(&first, 6999));
        assert!(!keys.accepts(&first, 7000));
        assert!(keys.accepts(&second, 7000));

        // one that leaked is over with the next look
        rotate(&path, 0, 10_000).unwrap();
        assert!(!keys.accepts(&second, 10_000));
        assert!(keys.accepts(&key(), 10_000));
        // gone for a moment changes nothing
        let third = key();
        std::fs::remove_file(&path).unwrap();
        assert!(keys.accepts(&third, 20_000));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
