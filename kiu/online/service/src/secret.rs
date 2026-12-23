//! Tokens, their hashes and invitation codes.

use std::sync::{Mutex, PoisonError};

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use base64::prelude::{Engine, BASE64_URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

use crate::service::Fail;

/// No I, L, O or U, they are read as something else.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn random<const N: usize>() -> Result<[u8; N], Fail> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|error| Fail::broken("no randomness", error))?;
    Ok(bytes)
}

/// 256 random bits behind a prefix that says what they are for.
pub fn token(prefix: &str) -> Result<String, Fail> {
    Ok(prefix.to_owned() + &BASE64_URL_SAFE_NO_PAD.encode(random::<32>()?))
}

/// An ID, no secret but nothing to count up either.
pub fn id(prefix: &str) -> Result<String, Fail> {
    Ok(prefix.to_owned() + &BASE64_URL_SAFE_NO_PAD.encode(random::<16>()?))
}

/// What is stored of a secret. They are random and long, so a plain hash does.
pub fn hash(secret: &str) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(secret))
}

/// 60 random bits, `XXXX-XXXX-XXXX`.
pub fn invite_code() -> Result<String, Fail> {
    let letters = random::<12>()?.map(|byte| char::from(LETTERS[usize::from(byte & 31)]));
    let group = |at: usize| letters[at..at + 4].iter().collect::<String>();
    Ok([group(0), group(4), group(8)].join("-"))
}

/// The letters of a code however it was typed.
fn plain(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|letter| match letter.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect()
}

pub fn invite_hash(code: &str) -> String {
    hash(&plain(code))
}

/// A friend code as it is kept, none if it can't be one.
pub fn friend_code(typed: &str) -> Option<String> {
    let plain = plain(typed);
    (plain.len() == 12).then(|| [&plain[..4], &plain[4..8], &plain[8..]].join("-"))
}

/// One at a time: each takes 19 MiB, and anybody can ask for one.
static HASHING: Mutex<()> = Mutex::new(());

/// Of what a person thought up, so slow on purpose. Not within a transaction.
pub fn password_hash(password: &str) -> Result<String, Fail> {
    let salt = SaltString::encode_b64(&random::<16>()?)
        .map_err(|error| Fail::broken("a password's salt", error))?;
    let _one = HASHING.lock().unwrap_or_else(PoisonError::into_inner);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|error| Fail::broken("hashing a password", error))?;
    Ok(hash.to_string())
}

pub fn password_fits(password: &str, hash: &str) -> Result<bool, Fail> {
    let hash = PasswordHash::new(hash).map_err(|error| Fail::broken("a stored password", error))?;
    let _one = HASHING.lock().unwrap_or_else(PoisonError::into_inner);
    let fits = Argon2::default().verify_password(password.as_bytes(), &hash);
    Ok(fits.is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_survives_being_typed() {
        let typed = [" synt het1 c0de", "SYNT-HETI-CODE", "synthetlcode"];
        for typed in typed {
            assert!(
                invite_hash(typed) == invite_hash("SYNT-HET1-C0DE"),
                "{typed}"
            );
        }
        assert!(invite_hash("SYNT-HET2-C0DE") != invite_hash("SYNT-HET1-C0DE"));
        let code = invite_code().unwrap();
        assert_eq!(code.len(), 14);
        assert_ne!(code, invite_code().unwrap());
    }
}
