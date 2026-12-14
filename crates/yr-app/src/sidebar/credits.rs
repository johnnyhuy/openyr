//! Sidebar digits approach the local balance once per simulation tick.

use yr_sim::Sim;

const MAX_STEP: u64 = 143;
const DIVISOR: u64 = 8;

fn next(shown: i64, target: i64) -> i64 {
    let step = (shown.abs_diff(target) / DIVISOR).clamp(1, MAX_STEP) as i64;
    match target.cmp(&shown) {
        std::cmp::Ordering::Greater => shown + step,
        std::cmp::Ordering::Less => shown - step,
        std::cmp::Ordering::Equal => shown,
    }
}

// Skip the constant-rate part of the opening count. A save can have a
// very large tick or balance, so never loop over either input.
fn opening(balance: i64, tick: u64) -> i64 {
    if balance <= 0 {
        return balance;
    }
    let full = (balance as u64 / MAX_STEP)
        .saturating_sub(DIVISOR - 1)
        .min(tick);
    let mut shown = (full * MAX_STEP) as i64;
    for _ in full..tick {
        if shown == balance {
            break;
        }
        shown = next(shown, balance);
    }
    shown
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Counter(Option<i64>);

impl Counter {
    pub(crate) fn initial(sim: &Sim, mobile: bool) -> Self {
        let balance = sim.credits();
        let shown = if mobile {
            opening(balance, sim.tick())
        } else {
            balance
        };
        Self::from_value(shown, balance)
    }

    pub(crate) fn from_value(shown: i64, balance: i64) -> Self {
        Self((shown >= 0 && balance >= 0 && shown != balance).then_some(shown))
    }

    pub(crate) fn value(self, balance: i64) -> i64 {
        self.0.unwrap_or(balance)
    }

    pub(crate) fn advance(&mut self, shown: i64, balance: i64) {
        *self = Self::from_value(next(shown, balance), balance);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{session::save_tests::fresh, sidebar, snapshot};

    #[test]
    fn opening_and_refund_samples_follow_the_counter() {
        // The captures skip intermediate displayed values.
        for (start, target, ticks, samples) in [
            (
                0,
                5000,
                76,
                &[
                    143, 429, 1001, 3861, 4331, 4607, 4769, 4863, 4919, 4944, 4966, 4979, 4986,
                    4990, 4994, 4997, 5000,
                ][..],
            ),
            (
                0,
                10000,
                111,
                &[
                    286, 572, 1001, 2145, 2860, 3718, 5291, 7150, 7579, 9992, 9995, 9997, 10000,
                ],
            ),
            (8978, 9200, 37, &[9170, 9185, 9188, 9194, 9199, 9200]),
            (
                9400,
                10000,
                44,
                &[
                    9597, 9729, 9817, 9876, 9926, 9950, 9969, 9978, 9984, 9988, 9991, 9995, 9998,
                    10000,
                ],
            ),
        ] {
            let mut shown = start;
            let mut seen = 0;
            for t in 1..=ticks {
                assert_ne!(shown, target);
                shown = next(shown, target);
                if start == 0 {
                    assert_eq!(opening(target, t), shown);
                }
                if samples.get(seen) == Some(&shown) {
                    seen += 1;
                }
            }
            assert_eq!(seen, samples.len());
            assert_eq!(shown, target);
            assert_eq!(next(shown, target), target);
        }
        assert_eq!(next(5000, 1000), 4857);
        assert_eq!(next(5000, 4993), 4999);
        assert_eq!(next(150, 70), 140);
        assert_eq!(next(140, 220), 150);
    }

    #[test]
    fn starting_counter_keeps_the_original_balance_and_save_profile() {
        let mut s = fresh("GI", 200, None);
        s.sim.set_credits(5000);
        s.match_config.mobile_start = true;
        s.credit_counter = Counter::initial(&s.sim, true);
        let proof = std::env::var_os("OPENYR_READY_PROOF").map(std::path::PathBuf::from);
        let mut pixels = vec![0; 168 * 300 * 4];
        for tick in 1..=76 {
            s.step(&[]);
            assert_eq!(s.displayed_credits(), opening(5000, tick));
            assert_eq!(s.sim.credits(), 5000);
            let saved = snapshot::encode(&s).unwrap();
            assert_eq!(&saved[8..12], &4u32.to_le_bytes());
            sidebar::draw(
                &mut pixels,
                168,
                300,
                &s,
                sidebar::Category::Structures,
                None,
            );
            assert_eq!(saved, snapshot::encode(&s).unwrap());
            if let Some(dir) = &proof {
                std::fs::create_dir_all(dir).unwrap();
                std::fs::write(
                    dir.join(format!("count-{tick:03}.png")),
                    yr_render::png::encode_rgba(168, 16, &pixels[..168 * 16 * 4]),
                )
                .unwrap();
            }
        }
    }

    #[test]
    fn opening_is_bounded_at_large_ticks_and_balances() {
        for balance in [1, 7, 8, 143, 1143, 1144, 1145, 1286, 1287, 10000, i64::MAX] {
            let mut shown = 0;
            for tick in 0..140 {
                assert_eq!(opening(balance, tick), shown);
                shown = next(shown, balance);
            }
            assert_eq!(opening(balance, u64::MAX), balance);
        }
        assert_eq!(next(i64::MAX, i64::MIN), i64::MAX - 143);
        assert_eq!(next(i64::MIN, i64::MAX), i64::MIN + 143);
    }

    #[test]
    fn transient_counter_resumes_and_rejects_damaged_envelopes() {
        let mut s = fresh("GI", 200, None);
        s.sim.set_credits(10_000);
        s.credit_counter = Counter::from_value(9400, 10_000);
        for _ in 0..3 {
            s.step(&[]);
        }
        let save = snapshot::encode(&s).unwrap();
        assert_eq!(&save[8..12], &8u32.to_le_bytes());
        let mut loaded = fresh("GI", 200, None);
        let before = snapshot::encode(&loaded).unwrap();
        for n in 41..=54 {
            assert!(snapshot::restore(&mut loaded, &save[..n]).is_err());
        }
        let mut bad = save.clone();
        bad[46..54].copy_from_slice(&(-1i64).to_le_bytes());
        assert!(snapshot::restore(&mut loaded, &bad).is_err());
        assert_eq!(snapshot::encode(&loaded).unwrap(), before);
        snapshot::restore(&mut loaded, &save).unwrap();
        assert_eq!(loaded.displayed_credits(), 9597);
        assert_eq!(snapshot::encode(&loaded).unwrap(), save);
        for _ in 3..44 {
            assert_eq!(loaded.sim.credits(), 10_000);
            loaded.step(&[]);
            s.step(&[]);
            assert_eq!(loaded.displayed_credits(), s.displayed_credits());
            assert_eq!(loaded.sim.state_hash(), s.sim.state_hash());
        }
        assert_eq!(loaded.displayed_credits(), 10_000);
        assert_eq!(
            &snapshot::encode(&loaded).unwrap()[8..12],
            &4u32.to_le_bytes()
        );
    }
}
