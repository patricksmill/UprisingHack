//! How much somebody may do in a time: buckets that empty with use and fill up
//! again by themselves. They get told the time, so tests move it.

use std::collections::HashMap;
use std::hash::Hash;
use std::net::{IpAddr, Ipv6Addr};

use serde::Deserialize;

/// `burst` at once, then one more every `every_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rate {
    pub burst: u32,
    pub every_ms: u32,
}

impl Rate {
    pub const fn new(burst: u32, every_ms: u32) -> Rate {
        Rate { burst, every_ms }
    }

    pub fn is_valid(&self) -> bool {
        self.burst > 0 && self.every_ms > 0
    }
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    level: f64,
    at: i64,
}

impl Bucket {
    fn full(most: f64, now: i64) -> Bucket {
        Bucket {
            level: most,
            at: now,
        }
    }

    /// A clock that was set back gives nothing and takes nothing.
    fn fill(&mut self, most: f64, per_ms: f64, now: i64) {
        let passed = now.saturating_sub(self.at).max(0) as f64;
        self.level = (self.level + passed * per_ms).min(most);
        self.at = now;
    }
}

/// A bucket for each of many, forgotten once it is full again.
pub struct Buckets<K> {
    rate: Rate,
    /// how many to know at once, all others share one
    most: usize,
    known: HashMap<K, Bucket>,
    others: Bucket,
    swept: i64,
}

impl<K: Hash + Eq + Clone> Buckets<K> {
    pub fn new(rate: Rate, most: usize) -> Buckets<K> {
        Buckets {
            rate,
            most,
            known: HashMap::new(),
            others: Bucket::full(f64::from(rate.burst), 0),
            swept: i64::MIN,
        }
    }

    fn bucket(&mut self, key: &K, now: i64) -> &mut Bucket {
        let (burst, per_ms) = (
            f64::from(self.rate.burst),
            1.0 / f64::from(self.rate.every_ms),
        );
        let is_new = !self.known.contains_key(key);
        // at most once a second, looking thru all of them takes a moment
        if is_new && self.known.len() >= self.most && self.swept.saturating_add(1000) <= now {
            self.swept = now;
            self.known.retain(|_, bucket| {
                bucket.fill(burst, per_ms, now);
                bucket.level < burst
            });
        }
        let bucket = if is_new && self.known.len() >= self.most {
            &mut self.others
        } else {
            self.known
                .entry(key.clone())
                .or_insert(Bucket::full(burst, now))
        };
        bucket.fill(burst, per_ms, now);
        bucket
    }

    /// Takes `count` if they are there, or says how many milliseconds until they are.
    pub fn take(&mut self, key: &K, count: u32, now: i64) -> Result<(), u64> {
        let every = f64::from(self.rate.every_ms);
        let count = f64::from(count);
        let bucket = self.bucket(key, now);
        if bucket.level >= count {
            bucket.level -= count;
            return Ok(());
        }
        Err(((count - bucket.level) * every).ceil() as u64)
    }

    /// Takes them whether they are there or not, down to none.
    pub fn charge(&mut self, key: &K, count: u32, now: i64) {
        let bucket = self.bucket(key, now);
        bucket.level = (bucket.level - f64::from(count)).max(0.0);
    }

    /// Gives back what turned out not to count.
    pub fn give_back(&mut self, key: &K, count: u32, now: i64) {
        let burst = f64::from(self.rate.burst);
        let bucket = self.bucket(key, now);
        bucket.level = (bucket.level + f64::from(count)).min(burst);
    }

    pub fn len(&self) -> usize {
        self.known.len()
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }
}

/// Bytes over time. Nothing is thrown away: whoever goes over waits.
#[derive(Debug)]
pub struct Flow {
    per_second: u64,
    bucket: Bucket,
}

impl Flow {
    /// Two seconds' worth may come at once.
    pub fn new(per_second: u64, now: i64) -> Flow {
        Flow {
            per_second,
            bucket: Bucket::full(per_second as f64 * 2.0, now),
        }
    }

    /// Counts bytes that went thru and says how many milliseconds to hold off
    /// the next.
    pub fn spend(&mut self, bytes: u64, now: i64) -> u64 {
        let per_ms = self.per_second as f64 / 1000.0;
        self.bucket.fill(self.per_second as f64 * 2.0, per_ms, now);
        self.bucket.level -= bytes as f64;
        (-self.bucket.level / per_ms).max(0.0).ceil() as u64
    }
}

/// What counts as one address: of IPv6 the network, a home has a whole one.
pub fn neighbourhood(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => {
            let [a, b, c, d, ..] = address.segments();
            Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0).into()
        }
        address => address,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_then_one_at_a_time() {
        let mut buckets = Buckets::new(Rate::new(3, 100), 10);
        for _ in 0..3 {
            assert_eq!(buckets.take(&"a", 1, 1000), Ok(()));
        }
        assert_eq!(buckets.take(&"a", 1, 1000), Err(100));
        assert_eq!(buckets.take(&"a", 1, 1060), Err(40));
        assert_eq!(buckets.take(&"b", 1, 1060), Ok(()), "somebody else");
        assert_eq!(buckets.take(&"a", 1, 1100), Ok(()));
        assert_eq!(buckets.take(&"a", 1, 1100), Err(100));
        // never more than the burst, however long it was
        assert_eq!(buckets.take(&"a", 3, 1_000_000), Ok(()));
        assert_eq!(buckets.take(&"a", 1, 1_000_000), Err(100));
        // a clock set back frees nobody and locks nobody up
        assert_eq!(buckets.take(&"a", 1, 5), Err(100));
        assert_eq!(buckets.take(&"a", 1, 105), Ok(()));
    }

    #[test]
    fn charging_and_giving_back_stay_within_the_bucket() {
        let mut buckets = Buckets::new(Rate::new(3, 100), 10);
        buckets.charge(&"a", 50, 0);
        assert_eq!(buckets.take(&"a", 1, 0), Err(100));
        buckets.give_back(&"a", 50, 0);
        assert_eq!(buckets.take(&"a", 3, 0), Ok(()));
        assert_eq!(buckets.take(&"a", 1, 0), Err(100));
    }

    #[test]
    fn knows_only_so_many() {
        let mut buckets = Buckets::new(Rate::new(2, 1000), 3);
        for key in 0..3 {
            buckets.take(&key, 2, 0).unwrap();
        }
        // strangers share one, those known keep theirs
        assert_eq!(buckets.take(&3, 1, 0), Ok(()));
        assert_eq!(buckets.take(&4, 1, 0), Ok(()));
        assert_eq!(buckets.take(&5, 1, 0), Err(1000));
        assert_eq!(buckets.take(&0, 1, 0), Err(1000));
        assert_eq!(buckets.len(), 3);
        // full ones are forgotten when there is a need
        buckets.take(&6, 1, 2000).unwrap();
        assert_eq!(buckets.len(), 1);
    }

    #[test]
    fn a_flow_holds_off_and_loses_nothing() {
        let mut flow = Flow::new(1000, 0);
        assert_eq!(flow.spend(2000, 0), 0);
        assert_eq!(flow.spend(500, 0), 500);
        assert_eq!(flow.spend(500, 500), 500);
        assert_eq!(flow.spend(0, 1000), 0);
        assert_eq!(flow.spend(2000, 9000), 0);
    }

    #[test]
    fn a_home_is_one_address() {
        let same = |a: &str, b: &str| {
            let [a, b] = [a, b].map(|text| neighbourhood(text.parse().unwrap()));
            a == b
        };
        assert!(same("2001:db8:1:2::3", "2001:db8:1:2:ffff::9"));
        assert!(!same("2001:db8:1:2::3", "2001:db8:1:3::3"));
        assert!(same("::ffff:192.0.2.1", "192.0.2.1"));
        assert!(!same("192.0.2.2", "192.0.2.1"));
    }
}
