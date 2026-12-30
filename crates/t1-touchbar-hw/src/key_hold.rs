//! Which synthesized keys are down, and when each may come up.
//!
//! Programs that look once per frame at which keys are down miss a press that
//! ends before they look, so every press lasts at least [`MINIMUM_PRESS`]. A
//! release asked for sooner waits, without blocking the service loop.

use std::time::{Duration, Instant};

use crate::wire::KeyCode;

/// Longer than a frame at 30 per second.
pub(crate) const MINIMUM_PRESS: Duration = Duration::from_millis(40);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyEdge {
    Press(KeyCode),
    Release(KeyCode),
}

#[derive(Clone, Copy, Debug)]
struct HeldKey {
    key: KeyCode,
    pressed_at: Instant,
    releasing: bool,
}

/// Returned edges must be emitted in order.
#[derive(Debug, Default)]
pub(crate) struct KeyHolds {
    held: Vec<HeldKey>,
    touching: bool,
}

impl KeyHolds {
    /// Presses a key until it is released. One already down stays down.
    pub(crate) fn press(&mut self, key: KeyCode, now: Instant) -> Vec<KeyEdge> {
        if self
            .held
            .iter()
            .any(|held| held.key == key && !held.releasing)
        {
            return Vec::new();
        }
        self.begin(key, now, false)
    }

    /// Presses a key for the minimum time.
    pub(crate) fn tap(&mut self, key: KeyCode, now: Instant) -> Vec<KeyEdge> {
        self.begin(key, now, true)
    }

    /// Lets a key go, once it has been down for the minimum time.
    pub(crate) fn release(&mut self, key: KeyCode) {
        for held in &mut self.held {
            held.releasing |= held.key == key;
        }
    }

    /// Follows the digitizer: when the last finger lifts, no key stays down,
    /// even if the renderer has stopped responding.
    pub(crate) fn observe_touch(&mut self, touching: bool) {
        if self.touching && !touching {
            for held in &mut self.held {
                held.releasing = true;
            }
        }
        self.touching = touching;
    }

    /// Takes the releases whose time has come.
    pub(crate) fn take_due(&mut self, now: Instant) -> Vec<KeyEdge> {
        self.held
            .extract_if(.., |held| {
                held.releasing && now.duration_since(held.pressed_at) >= MINIMUM_PRESS
            })
            .map(|held| KeyEdge::Release(held.key))
            .collect()
    }

    /// Forgets every key, after the keyboard has released them all.
    pub(crate) fn clear(&mut self) {
        self.held.clear();
    }

    fn begin(&mut self, key: KeyCode, now: Instant, releasing: bool) -> Vec<KeyEdge> {
        let mut edges = Vec::new();
        if let Some(index) = self.held.iter().position(|held| held.key == key) {
            self.held.remove(index);
            edges.push(KeyEdge::Release(key));
        }
        self.held.push(HeldKey {
            key,
            pressed_at: now,
            releasing,
        });
        edges.push(KeyEdge::Press(key));
        edges
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyCode::{Escape, F12};
    use KeyEdge::{Press, Release};

    const NOTHING: [KeyEdge; 0] = [];

    #[test]
    fn a_tap_lasts_the_minimum_time() {
        let start = Instant::now();
        let mut keys = KeyHolds::default();
        assert_eq!(keys.tap(Escape, start), [Press(Escape)]);
        assert_eq!(keys.take_due(start), NOTHING);
        let early = start + MINIMUM_PRESS / 2;
        assert_eq!(keys.take_due(early), NOTHING);
        assert_eq!(keys.take_due(start + MINIMUM_PRESS), [Release(Escape)]);
        assert_eq!(keys.take_due(start + MINIMUM_PRESS * 2), NOTHING);
    }

    #[test]
    fn a_key_stays_down_until_its_released() {
        let start = Instant::now();
        let later = start + Duration::from_secs(5);
        let mut keys = KeyHolds::default();
        assert_eq!(keys.press(F12, start), [Press(F12)]);
        assert_eq!(keys.press(F12, later), NOTHING, "already down");
        keys.release(Escape);
        assert_eq!(keys.take_due(later), NOTHING);
        keys.release(F12);
        assert_eq!(keys.take_due(later), [Release(F12)]);
        keys.release(F12);
        assert_eq!(keys.take_due(later), NOTHING, "already up");
    }

    #[test]
    fn a_quick_release_waits_and_a_new_press_ends_the_old_one() {
        let start = Instant::now();
        let again = start + Duration::from_millis(10);
        let mut keys = KeyHolds::default();
        assert_eq!(keys.press(Escape, start), [Press(Escape)]);
        keys.release(Escape);
        assert_eq!(keys.take_due(again), NOTHING);
        assert_eq!(keys.press(Escape, again), [Release(Escape), Press(Escape)]);
        assert_eq!(keys.take_due(start + MINIMUM_PRESS * 9), NOTHING, "held");
    }

    #[test]
    fn lifting_the_last_finger_releases_every_key() {
        let start = Instant::now();
        let later = start + MINIMUM_PRESS;
        let mut keys = KeyHolds::default();
        keys.observe_touch(true);
        keys.press(Escape, start);
        keys.press(F12, start);
        keys.observe_touch(true);
        assert_eq!(keys.take_due(later), NOTHING);
        keys.observe_touch(false);
        assert_eq!(keys.take_due(later), [Release(Escape), Release(F12)]);
        // A quick tap's press can arrive after the finger has gone; its release follows.
        keys.press(Escape, later);
        keys.observe_touch(false);
        assert_eq!(keys.take_due(later + MINIMUM_PRESS), NOTHING);
    }
}
