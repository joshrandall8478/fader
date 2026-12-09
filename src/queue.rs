//! The play queue: an ordered list of tracks plus shuffle and repeat.
//!
//! `items` holds tracks in the order they were added; `order` is the play
//! order (indices into `items`), which is either the identity or a shuffle.
//! `pos` points into `order`.

use crate::{config::RepeatMode, library::TrackId};

#[derive(Clone, Debug, Default)]
pub struct Queue {
    items: Vec<TrackId>,
    order: Vec<usize>,
    pos: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
}

impl Queue {
    pub fn new(shuffle: bool, repeat: RepeatMode) -> Self {
        Self {
            shuffle,
            repeat,
            ..Self::default()
        }
    }

    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.repeat = repeat;
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Position of the current track in play order.
    pub fn position(&self) -> Option<usize> {
        self.pos
    }

    pub fn current(&self) -> Option<TrackId> {
        self.pos.map(|p| self.items[self.order[p]])
    }

    /// Replaces the queue with `items` and makes `items[start]` current.
    pub fn set(&mut self, items: Vec<TrackId>, start: usize) -> Option<TrackId> {
        self.items = items;
        if self.items.is_empty() {
            self.order.clear();
            self.pos = None;
            return None;
        }
        let start = start.min(self.items.len() - 1);
        self.order = (0..self.items.len()).collect();
        self.pos = Some(start);
        if self.shuffle {
            self.reshuffle_keeping_current();
        }
        self.current()
    }

    /// Tracks in play order, as `(order position, track)`.
    pub fn iter(&self) -> impl Iterator<Item = (usize, TrackId)> + '_ {
        self.order
            .iter()
            .enumerate()
            .map(|(p, &i)| (p, self.items[i]))
    }

    /// The tracks that will play after the current one (ignoring repeat).
    pub fn upcoming(&self) -> impl Iterator<Item = (usize, TrackId)> + '_ {
        let start = self.pos.map_or(0, |p| p + 1);
        self.iter().skip(start)
    }

    /// Advances and returns the new current track. `auto` is true when the
    /// previous track ended by itself (only then does repeat-one apply).
    pub fn next(&mut self, auto: bool) -> Option<TrackId> {
        let pos = self.pos?;
        if auto && self.repeat == RepeatMode::One {
            return self.current();
        }
        if pos + 1 < self.order.len() {
            self.pos = Some(pos + 1);
        } else if self.repeat != RepeatMode::Off {
            if self.shuffle {
                fastrand::shuffle(&mut self.order);
            }
            self.pos = Some(0);
        } else {
            return None;
        }
        self.current()
    }

    pub fn previous(&mut self) -> Option<TrackId> {
        let pos = self.pos?;
        if pos > 0 {
            self.pos = Some(pos - 1);
        } else if self.repeat == RepeatMode::All {
            self.pos = Some(self.order.len() - 1);
        }
        self.current()
    }

    /// Makes the track at play-order position `pos` current.
    pub fn jump_to(&mut self, pos: usize) -> Option<TrackId> {
        if pos < self.order.len() {
            self.pos = Some(pos);
        }
        self.current()
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if self.shuffle == on {
            return;
        }
        self.shuffle = on;
        if on {
            self.reshuffle_keeping_current();
        } else {
            let current_item = self.pos.map(|p| self.order[p]);
            self.order = (0..self.items.len()).collect();
            self.pos = current_item;
        }
    }

    /// Inserts tracks to play right after the current one.
    pub fn play_next(&mut self, tracks: &[TrackId]) {
        let insert_at = self.pos.map_or(self.order.len(), |p| p + 1);
        for (k, &t) in tracks.iter().enumerate() {
            self.items.push(t);
            self.order.insert(insert_at + k, self.items.len() - 1);
        }
    }

    /// Appends tracks to the end of the play order.
    pub fn append(&mut self, tracks: &[TrackId]) {
        for &t in tracks {
            self.items.push(t);
            self.order.push(self.items.len() - 1);
        }
    }

    /// Removes the entry at play-order position `pos`. Removing the current
    /// track leaves `pos` pointing at what was the next track.
    pub fn remove(&mut self, pos: usize) {
        if pos >= self.order.len() {
            return;
        }
        let item = self.order.remove(pos);
        self.items.remove(item);
        for i in &mut self.order {
            if *i > item {
                *i -= 1;
            }
        }
        self.pos = match self.pos {
            _ if self.order.is_empty() => None,
            Some(p) if pos < p => Some(p - 1),
            Some(p) if pos == p => Some(p.min(self.order.len() - 1)),
            other => other,
        };
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.order.clear();
        self.pos = None;
    }

    /// Shuffles everything except the current track, which moves to the front.
    fn reshuffle_keeping_current(&mut self) {
        let current_item = self.pos.map(|p| self.order[p]);
        let mut rest: Vec<usize> = (0..self.items.len())
            .filter(|i| Some(*i) != current_item)
            .collect();
        fastrand::shuffle(&mut rest);
        self.order = current_item.into_iter().chain(rest).collect();
        self.pos = current_item.map(|_| 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(q: &Queue) -> Vec<TrackId> {
        q.iter().map(|(_, t)| t).collect()
    }

    #[test]
    fn plays_through_and_stops_without_repeat() {
        let mut q = Queue::new(false, RepeatMode::Off);
        assert_eq!(q.set(vec![10, 11, 12], 1), Some(11));
        assert_eq!(q.next(true), Some(12));
        assert_eq!(q.next(true), None);
        assert_eq!(q.current(), Some(12), "stays on last track");
        assert_eq!(q.previous(), Some(11));
    }

    #[test]
    fn repeat_all_wraps_and_repeat_one_only_on_auto() {
        let mut q = Queue::new(false, RepeatMode::All);
        q.set(vec![1, 2], 1);
        assert_eq!(q.next(true), Some(1));
        assert_eq!(q.previous(), Some(2));

        q.set_repeat(RepeatMode::One);
        assert_eq!(
            q.next(true),
            Some(2),
            "repeat one replays when a track ends"
        );
        assert_eq!(q.next(false), Some(1), "but the next button still advances");
    }

    #[test]
    fn shuffle_keeps_current_first_and_contains_everything() {
        let mut q = Queue::new(true, RepeatMode::Off);
        let items: Vec<TrackId> = (0..50).collect();
        q.set(items.clone(), 7);
        assert_eq!(q.current(), Some(7));
        assert_eq!(q.position(), Some(0));
        let mut all = order(&q);
        all.sort();
        assert_eq!(all, items);

        q.next(false);
        let now = q.current();
        q.set_shuffle(false);
        assert_eq!(q.current(), now, "toggling shuffle keeps the current track");
        assert_eq!(order(&q), items);
    }

    #[test]
    fn play_next_and_append() {
        let mut q = Queue::new(false, RepeatMode::Off);
        q.set(vec![1, 2, 3], 0);
        q.play_next(&[9, 8]);
        q.append(&[7]);
        assert_eq!(order(&q), vec![1, 9, 8, 2, 3, 7]);
        assert_eq!(
            q.upcoming().map(|(_, t)| t).collect::<Vec<_>>(),
            vec![9, 8, 2, 3, 7]
        );
    }

    #[test]
    fn remove_adjusts_position() {
        let mut q = Queue::new(false, RepeatMode::Off);
        q.set(vec![1, 2, 3, 4], 2);
        q.remove(0);
        assert_eq!(q.current(), Some(3));
        q.remove(1); // the current track
        assert_eq!(q.current(), Some(4));
        q.remove(1);
        assert_eq!(q.current(), Some(2));
        q.remove(0);
        assert_eq!(q.current(), None);
        assert!(q.is_empty());
    }
}
