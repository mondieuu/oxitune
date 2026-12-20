//! Çalma sırası: ekranda görünen listenin, çalmaya başlandığı andaki kopyası.
//! Karıştırma ve tekrar birbirinden bağımsızdır; karıştırırken her parça bir
//! kez çalınmadan sıra başa dönmez.

use serde::{Deserialize, Serialize};

use crate::track::Track;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Queue {
    pub tracks: Vec<Track>,
    /// Çalınma sırası: `tracks` indeksleri.
    order: Vec<usize>,
    shuffle: bool,
    pub repeat: Repeat,
}

impl Queue {
    pub fn set(&mut self, tracks: Vec<Track>, start: usize, random: impl FnMut() -> u64) {
        self.tracks = tracks;
        self.rebuild(Some(start), random);
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    /// Karıştırmayı açar ya da kapatır; çalan parça (`current`) değişmez.
    pub fn set_shuffle(&mut self, on: bool, current: Option<usize>, random: impl FnMut() -> u64) {
        self.shuffle = on;
        self.rebuild(current, random);
    }

    fn rebuild(&mut self, current: Option<usize>, mut random: impl FnMut() -> u64) {
        self.order = (0..self.tracks.len()).collect();
        if !self.shuffle {
            return;
        }
        for i in (1..self.order.len()).rev() {
            self.order.swap(i, (random() % (i as u64 + 1)) as usize);
        }
        // Çalan parça başa alınır ki ötekilerin hepsi ondan sonra gelsin.
        if let Some(at) = self.order.iter().position(|i| Some(*i) == current) {
            self.order.swap(0, at);
        }
    }

    /// `current` parçasından sonra çalınacak indeks. `auto`: parça
    /// kendiliğinden bitti (tek parça tekrarı yalnızca o zaman geçerlidir).
    pub fn next(&self, current: usize, auto: bool) -> Option<usize> {
        if auto && self.repeat == Repeat::One {
            return (current < self.tracks.len()).then_some(current);
        }
        let at = self.order.iter().position(|i| *i == current)?;
        match self.order.get(at + 1) {
            Some(next) => Some(*next),
            None if self.repeat == Repeat::All => self.order.first().copied(),
            None => None,
        }
    }

    /// Parçayı çalan parçanın hemen arkasına koyar; indeksini döndürür.
    /// Var olan indeksler değişmez.
    pub fn insert_next(&mut self, current: Option<usize>, track: Track) -> usize {
        let index = self.tracks.len();
        self.tracks.push(track);
        let at = current.and_then(|c| self.order.iter().position(|i| *i == c)).map_or(0, |at| at + 1);
        self.order.insert(at.min(self.order.len()), index);
        index
    }

    /// Parçayı sıranın sonuna ekler; indeksini döndürür.
    pub fn push(&mut self, track: Track) -> usize {
        let index = self.tracks.len();
        self.tracks.push(track);
        self.order.push(index);
        index
    }

    /// `current` parçasından sonra çalınacak indeksler, çalınma sırasıyla.
    pub fn upcoming(&self, current: usize) -> Vec<usize> {
        match self.order.iter().position(|i| *i == current) {
            Some(at) => self.order[at + 1..].to_vec(),
            None => Vec::new(),
        }
    }

    /// Parçayı sıradan çıkarır. Sonraki indeksler bir azalır; çağıran, çalan
    /// parçanın indeksini `Queue::shifted` ile düzeltir.
    pub fn remove(&mut self, index: usize) {
        if index >= self.tracks.len() {
            return;
        }
        self.tracks.remove(index);
        self.order.retain(|i| *i != index);
        for i in &mut self.order {
            if *i > index {
                *i -= 1;
            }
        }
    }

    /// `removed` çıkarıldıktan sonra `index` parçasının yeni indeksi.
    pub fn shifted(index: usize, removed: usize) -> usize {
        if index > removed {
            index - 1
        } else {
            index
        }
    }

    /// Sıradaki bir parçayı çalınma sırasında bir basamak yukarı ya da aşağı taşır.
    pub fn nudge(&mut self, index: usize, earlier: bool) {
        let Some(at) = self.order.iter().position(|i| *i == index) else { return };
        let to = if earlier { at.checked_sub(1) } else { Some(at + 1).filter(|to| *to < self.order.len()) };
        if let Some(to) = to {
            self.order.swap(at, to);
        }
    }

    pub fn previous(&self, current: usize) -> Option<usize> {
        let at = self.order.iter().position(|i| *i == current)?;
        match at.checked_sub(1) {
            Some(before) => self.order.get(before).copied(),
            None if self.repeat == Repeat::All => self.order.last().copied(),
            None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(count: usize, shuffle: bool, start: usize) -> Queue {
        let mut seed = 7u64;
        let mut random = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            seed >> 33
        };
        let mut queue = Queue { shuffle, ..Default::default() };
        queue.set(vec![Track::default(); count], start, &mut random);
        queue
    }

    #[test]
    fn plays_in_order_and_stops_at_the_end() {
        let q = queue(3, false, 1);
        assert_eq!((q.next(0, true), q.next(1, true), q.next(2, true)), (Some(1), Some(2), None));
        assert_eq!((q.previous(2), q.previous(0)), (Some(1), None));
        assert_eq!(queue(0, true, 0).next(0, true), None);
    }

    #[test]
    fn repeat_modes() {
        let mut q = queue(3, false, 0);
        q.repeat = Repeat::All;
        assert_eq!((q.next(2, true), q.previous(0)), (Some(0), Some(2)));
        q.repeat = Repeat::One;
        assert_eq!((q.next(1, true), q.next(1, false), q.next(2, false)), (Some(1), Some(2), None));
    }

    #[test]
    fn shuffle_plays_every_track_once() {
        let q = queue(50, true, 20);
        let mut seen = vec![20];
        while let Some(next) = q.next(*seen.last().unwrap(), true) {
            seen.push(next);
        }
        assert_ne!(seen, (20..50).collect::<Vec<_>>());
        seen.sort();
        assert_eq!(seen, (0..50).collect::<Vec<_>>());
    }

    #[test]
    fn the_queue_can_be_edited_while_playing() {
        let track = |name: &str| Track { title: name.into(), ..Default::default() };
        let mut q = queue(3, false, 0);
        let soon = q.insert_next(Some(0), track("araya"));
        let last = q.push(track("sona"));
        assert_eq!((soon, last), (3, 4));
        assert_eq!(q.upcoming(0), [3, 1, 2, 4]);

        q.nudge(1, true);
        assert_eq!(q.upcoming(0), [1, 3, 2, 4]);
        q.nudge(4, false);
        assert_eq!(q.upcoming(0), [1, 3, 2, 4], "son parça daha aşağı inmez");

        // 1 çıkarılınca sonrakiler bir kayar; çalan parça (0) yerinde kalır.
        q.remove(1);
        assert_eq!(q.upcoming(0), [2, 1, 3]);
        assert_eq!(q.tracks[2].title, "araya");
        assert_eq!((Queue::shifted(0, 1), Queue::shifted(4, 1)), (0, 3));

        // Boş sıraya eklenen parça ilk sıraya girer.
        let mut empty = Queue::default();
        assert_eq!(empty.insert_next(None, track("tek")), 0);
        assert_eq!(empty.next(0, true), None);
    }

    #[test]
    fn turning_shuffle_off_returns_to_list_order() {
        let mut q = queue(5, true, 2);
        q.set_shuffle(false, Some(2), || 0);
        assert_eq!((q.next(2, false), q.previous(2), q.shuffle()), (Some(3), Some(1), false));
    }
}
