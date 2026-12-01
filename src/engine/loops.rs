//! Make Loop: keys that move something round and round and come back exactly where they
//! started, so an animation can repeat without a seam.
//!
//! The keys are many and evenly spaced, with straight lines between them, sampled from a smooth
//! wave. (Smooth keys ease to a stop at the first and last key, which shows as a hitch at every
//! loop; straight lines between close samples never stop.) A loop is laid onto what is there:
//! existing keys are sampled at each new key's time and only the part the loop moves changes,
//! so loops can be stacked (a bubble that drifts and sways).

use super::animation::{sample, Channels, Key};
use std::f64::consts::TAU;

/// Keys per cycle of a wave.
pub const STEPS_PER_CYCLE: usize = 24;

/// How a loop moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// Up and down along one channel, round where it is: `+ amount * sin`.
    Sway,
    /// Grows and shrinks round where it is, as a share: `* (1 + amount * sin)`.
    Pulse,
    /// A figure of eight in two channels (sideways once, up and down twice per cycle).
    Drift,
    /// On and on at an even speed, by `amount` per cycle (a whole picture repeat, a whole
    /// turn, so every cycle ends looking as it began).
    Steady,
    /// Towards a second value and back (colours): `mix(base, other, (1 - cos) / 2)`.
    Blend,
}

/// What a loop does to the numbers of the thing it moves.
#[derive(Clone, Debug)]
pub struct Loop {
    pub motion: Motion,
    /// Which numbers it moves (indexes into the thing's channels). Drift uses the first two.
    pub channels: Vec<usize>,
    pub amount: f64,
    /// The other value of a Blend, one per channel.
    pub other: Vec<f64>,
    /// Whole cycles over the animation (at least 1).
    pub cycles: u32,
    /// Where in its cycle the loop starts, in turns (0..1).
    pub phase: f64,
}

impl Loop {
    /// The change at `turns` (the number of cycles gone, plus the phase) to `base`.
    fn at(&self, base: &[f64], turns: f64, since_start: f64) -> Vec<f64> {
        let mut v = base.to_vec();
        let a = turns * TAU;
        for (k, &c) in self.channels.iter().enumerate() {
            let Some(x) = v.get_mut(c) else { continue };
            match self.motion {
                Motion::Sway => *x += self.amount * a.sin(),
                Motion::Pulse => *x *= 1.0 + self.amount * a.sin(),
                Motion::Drift => {
                    *x += match k {
                        0 => self.amount * a.sin(),
                        1 => self.amount * 0.5 * (2.0 * a).sin(),
                        _ => 0.0,
                    }
                }
                Motion::Steady => *x += self.amount * since_start,
                Motion::Blend => {
                    let s = (1.0 - a.cos()) * 0.5;
                    let o = self.other.get(k).copied().unwrap_or(*x);
                    *x += (o - *x) * s;
                }
            }
        }
        v
    }

    /// Keys over `length` seconds: the loop laid onto `existing` keys (or onto `base` when
    /// there are none). The first and the last key match exactly (or differ by whole steps
    /// for Steady).
    pub fn keys<T: Channels>(&self, length: f64, existing: &[Key<T>], base: &T) -> Vec<Key<T>> {
        let cycles = self.cycles.max(1);
        let n = STEPS_PER_CYCLE * cycles as usize;
        (0..=n)
            .map(|i| {
                let f = i as f64 / n as f64;
                let time = f * length;
                let under = sample(existing, time).unwrap_or_else(|| base.clone());
                // at the very end the wave is back exactly at its start, so rounding leaves no
                // seam (Steady moves on by its whole steps)
                let turns = if i == n { self.phase } else { f * cycles as f64 + self.phase };
                let since = f * cycles as f64;
                let mut value = base.clone();
                value.write(&self.at(&under.read(), turns, since));
                Key { time, value, linear: true }
            })
            .collect()
    }
}

/// The phase of the `k`th of `n` things when their loops are staggered: spread evenly round
/// the cycle, so they never move in step.
pub fn staggered(phase: f64, k: usize, n: usize) -> f64 {
    phase + k as f64 / n.max(1) as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::track::Values;

    fn base() -> Values {
        Values(vec![1.0, 2.0, 3.0])
    }

    fn at(keys: &[Key<Values>], t: f64) -> Vec<f64> {
        sample(keys, t).unwrap().0
    }

    #[test]
    fn waves_end_exactly_where_they_start() {
        for motion in [Motion::Sway, Motion::Pulse, Motion::Drift, Motion::Blend] {
            let l = Loop { motion, channels: vec![0, 1], amount: 0.4, other: vec![5.0, -1.0], cycles: 3, phase: 0.13 };
            let keys = l.keys(10.0, &[], &base());
            assert_eq!(keys.first().unwrap().value, keys.last().unwrap().value, "{motion:?}");
            assert!(keys.iter().all(|k| k.linear));
            assert_eq!(keys.len(), 3 * STEPS_PER_CYCLE + 1);
        }
    }

    #[test]
    fn steady_moves_on_by_whole_steps() {
        let l = Loop { motion: Motion::Steady, channels: vec![1], amount: -1.0, other: vec![], cycles: 2, phase: 0.0 };
        let keys = l.keys(10.0, &[], &base());
        assert!((at(&keys, 10.0)[1] - 0.0).abs() < 1e-9, "two whole steps down");
        assert!((at(&keys, 2.5)[1] - 1.5).abs() < 1e-9, "an even speed");
        assert_eq!(at(&keys, 5.0)[0], 1.0, "other channels untouched");
    }

    #[test]
    fn sway_moves_round_where_it_is() {
        let l = Loop { motion: Motion::Sway, channels: vec![2], amount: 0.5, other: vec![], cycles: 1, phase: 0.0 };
        let keys = l.keys(4.0, &[], &base());
        assert!((at(&keys, 1.0)[2] - 3.5).abs() < 1e-3, "a quarter cycle in: the top");
        assert!((at(&keys, 3.0)[2] - 2.5).abs() < 1e-3, "three quarters: the bottom");
    }

    #[test]
    fn loops_lay_onto_existing_keys() {
        // a value going 0 -> 10 over the animation keeps going, with the sway on top
        let existing = vec![Key { time: 0.0, value: Values(vec![0.0]), linear: true }, Key { time: 4.0, value: Values(vec![10.0]), linear: true }];
        let l = Loop { motion: Motion::Sway, channels: vec![0], amount: 1.0, other: vec![], cycles: 1, phase: 0.0 };
        let keys = l.keys(4.0, &existing, &Values(vec![0.0]));
        assert!((at(&keys, 1.0)[0] - 3.5).abs() < 1e-3, "2.5 underneath, +1 sway");
        assert!((at(&keys, 2.0)[0] - 5.0).abs() < 1e-3);
    }

    #[test]
    fn staggered_phases_spread_round_the_cycle() {
        assert_eq!(staggered(0.0, 0, 4), 0.0);
        assert_eq!(staggered(0.0, 2, 4), 0.5);
    }
}
