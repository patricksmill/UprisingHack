//! Tokens, their hashes and invitation codes.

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

/// The hash of a code however it was typed.
pub fn invite_hash(code: &str) -> String {
    let plain: String = code
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|letter| match letter.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect();
    hash(&plain)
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
