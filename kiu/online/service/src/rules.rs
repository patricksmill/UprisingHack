//! Where rules about the game itself go. The service only knows who was in a
//! room and when; whether a result makes sense in the game is Codex's to say.
//! `service/rules/README.md` has how to add rules and test them.

use serde::Deserialize;
use uprising_contract::{Mode, PlayerResult};

/// What was agreed on about a round that was played to its end.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoundFacts {
    pub mode: Mode,
    /// the room's setup, see `Compatibility`
    pub profile: String,
    /// none if it isn't known, as with everything in `players`
    pub lasted_ms: Option<u64>,
    pub cpus: Option<u32>,
    pub players: Vec<PlayerResult>,
}

pub trait GameRules: Send + Sync {
    /// A short name for each thing that can't happen in the game, as in
    /// `more_deaths_than_time_allows`. With any the round doesn't count, and a
    /// moderator can see why. Nobody is punished for it.
    fn oddities(&self, round: &RoundFacts) -> Vec<String>;
}

/// Everything is possible.
pub struct NoRules;

impl GameRules for NoRules {
    fn oddities(&self, _: &RoundFacts) -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A round and what the rules are to find odd about it.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Vector {
        round: RoundFacts,
        oddities: Vec<String>,
    }

    /// Put the rules here once there are some.
    fn rules() -> impl GameRules {
        NoRules
    }

    #[test]
    fn the_rules_say_what_the_vectors_say() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/rules/vectors");
        let mut count = 0;
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let vector: Vector = serde_json::from_str(&text).unwrap();
            let found = rules().oddities(&vector.round);
            assert_eq!(found, vector.oddities, "{}", path.display());
            count += 1;
        }
        assert!(count > 0);
    }
}
