//! Sunucuya ulaşılamadığında bekleyen değişiklikler: biten dinlemeler ve
//! favoriler. Bağlantı gelince sırayla gönderilir; program kapansa da kaybolmaz.

use oxitune_plugins::jellyfin::Pending;
use serde::{Deserialize, Serialize};

/// Aylarca çevrimdışı kalınsa da liste sınırsız büyümesin.
const LIMIT: usize = 2000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Outbox {
    items: Vec<Pending>,
    /// Baştan kaç tanesi şu an gönderiliyor.
    #[serde(skip)]
    sending: usize,
}

impl Outbox {
    /// Favori değişikliğini ekler. Aynı öğenin gönderilmemiş ters değişikliği
    /// varsa ikisi birbirini götürür.
    pub fn favorite(&mut self, item: String, on: bool) {
        let same = |p: &Pending| matches!(p, Pending::Favorite { item: other, .. } if *other == item);
        let waiting = self.items[self.sending..].iter().position(same).map(|at| at + self.sending);
        if let Some(at) = waiting {
            let opposite = matches!(self.items[at], Pending::Favorite { on: old, .. } if old != on);
            if opposite {
                self.items.remove(at);
            }
            return;
        }
        self.push(Pending::Favorite { item, on });
    }

    pub fn played(&mut self, item: String, at: u64) {
        self.push(Pending::Played { item, at });
    }

    fn push(&mut self, pending: Pending) {
        self.items.push(pending);
        if self.items.len() > LIMIT && self.items.len() > self.sending {
            self.items.remove(self.sending);
        }
    }

    pub fn has_favorite(&self, id: &str) -> bool {
        self.items.iter().any(|p| matches!(p, Pending::Favorite { item, .. } if item == id))
    }

    /// Gönderilecekler; gönderim zaten sürüyorsa ya da bekleyen yoksa `None`.
    pub fn begin(&mut self) -> Option<Vec<Pending>> {
        if self.sending > 0 || self.items.is_empty() {
            return None;
        }
        self.sending = self.items.len();
        Some(self.items.clone())
    }

    /// Gönderim bitti: `done` içinde `true` olanlar artık beklemez.
    pub fn finish(&mut self, done: &[bool]) {
        self.sending = 0;
        let mut results = done.iter();
        self.items.retain(|_| results.next() != Some(&true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn favorite(item: &str, on: bool) -> Pending {
        Pending::Favorite { item: item.into(), on }
    }

    #[test]
    fn opposite_favourites_cancel_each_other() {
        let mut box_ = Outbox::default();
        box_.favorite("a".into(), true);
        box_.favorite("b".into(), true);
        box_.favorite("a".into(), false);
        assert_eq!(box_.items, [favorite("b", true)]);
        box_.favorite("b".into(), true);
        assert_eq!(box_.items.len(), 1);
    }

    #[test]
    fn changes_made_while_sending_are_kept() {
        let mut box_ = Outbox::default();
        box_.favorite("a".into(), true);
        assert_eq!(box_.begin().map(|b| b.len()), Some(1));
        assert!(box_.begin().is_none(), "aynı değişiklik iki kez gönderilmez");
        // "a" yola çıktı; geri alınması ayrıca gönderilmeli.
        box_.favorite("a".into(), false);
        box_.finish(&[true]);
        assert_eq!(box_.items, [favorite("a", false)]);
        assert!(box_.has_favorite("a"));
    }

    #[test]
    fn unsent_items_wait_for_the_next_try() {
        let mut box_ = Outbox::default();
        for i in 0..4 {
            box_.played(format!("{i}"), i);
        }
        box_.begin();
        // İlki gitti, ikincisi sonra denenecek, kalanlara sıra gelmedi.
        box_.finish(&[true, false]);
        let left: Vec<u64> = box_.items.iter().map(|p| if let Pending::Played { at, .. } = p { *at } else { 0 }).collect();
        assert_eq!(left, [1, 2, 3]);
    }

    #[test]
    fn the_oldest_is_dropped_when_full() {
        let mut box_ = Outbox::default();
        for i in 0..LIMIT as u64 + 5 {
            box_.played("x".into(), i);
        }
        assert_eq!(box_.items.len(), LIMIT);
        assert_eq!(box_.items[0], Pending::Played { item: "x".into(), at: 5 });
    }
}
