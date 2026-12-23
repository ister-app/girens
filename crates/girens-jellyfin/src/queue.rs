//! Play queues, which the server does not have: they are kept here for as
//! long as the application runs.

use std::collections::HashMap;

use girens_model::model::Item;
use girens_model::{Error, ItemId, PlayQueue, Result};

/// How many queues are kept; older ones are no longer played from.
const KEPT: usize = 8;

struct Queue {
    /// The entries as they play.
    items: Vec<Item>,
    /// The ids of the entries in the order they had before shuffling.
    order: Vec<ItemId>,
    shuffled: bool,
    selected: Option<ItemId>,
    /// The number the next entry gets.
    next: u64,
}

#[derive(Default)]
pub(crate) struct Queues {
    queues: HashMap<ItemId, Queue>,
    /// The ids of the queues, the oldest first.
    made: Vec<ItemId>,
    next: u64,
}

/// A number that cannot be guessed, for shuffling.
fn random() -> u64 {
    let mut bytes = [0u8; 8];
    // Without random numbers the order is that of the clock: still mixed.
    if getrandom::fill(&mut bytes).is_err() {
        let now = girens_model::time::SystemTime::now()
            .duration_since(girens_model::time::UNIX_EPOCH)
            .map(|since| since.as_nanos() as u64)
            .unwrap_or_default();
        return now.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    u64::from_le_bytes(bytes)
}

fn shuffle<T>(items: &mut [T]) {
    for last in (1..items.len()).rev() {
        let other = (random() % (last as u64 + 1)) as usize;
        items.swap(last, other);
    }
}

/// The queue an entry is of, from the id of the entry.
pub(crate) fn queue_of(entry: ItemId) -> Option<ItemId> {
    entry.as_str().split_once(':').map(|(queue, _)| ItemId::new(queue))
}

impl Queue {
    fn add(&mut self, queue: ItemId, mut item: Item) -> Item {
        let entry = ItemId::new(&format!("{queue}:{}", self.next));
        self.next += 1;
        item.play_queue_item_id = Some(entry);
        self.order.push(entry);
        item
    }

    fn position(&self, entry: ItemId) -> Option<usize> {
        self.items
            .iter()
            .position(|item| item.play_queue_item_id == Some(entry))
    }

    fn told(&self, id: ItemId) -> PlayQueue {
        PlayQueue {
            id,
            selected_item_id: self.selected,
            shuffled: self.shuffled,
            items: self.items.clone(),
        }
    }
}

impl Queues {
    /// Makes a queue of `items` that starts at the one with the id
    /// `start`, or at the first.
    pub(crate) fn create(&mut self, items: Vec<Item>, start: Option<ItemId>, shuffled: bool) -> PlayQueue {
        self.next += 1;
        // Not `0`: that is a queue no server knows of.
        let id = ItemId::new(&format!("q{}", self.next));
        let mut queue = Queue {
            items: Vec::new(),
            order: Vec::new(),
            shuffled: false,
            selected: None,
            next: 1,
        };
        let items: Vec<Item> = items.into_iter().map(|item| queue.add(id, item)).collect();
        queue.selected = items
            .iter()
            .find(|item| Some(item.rating_key) == start)
            .or(items.first())
            .and_then(|item| item.play_queue_item_id);
        queue.items = items;
        if shuffled {
            // What was asked for by name plays first; without it anything
            // does.
            let keep = start.and(queue.selected);
            queue.shuffle(keep);
            if keep.is_none() {
                queue.selected = queue.items.first().and_then(|item| item.play_queue_item_id);
            }
        }
        let told = queue.told(id);
        self.queues.insert(id, queue);
        self.made.push(id);
        while self.made.len() > KEPT {
            let gone = self.made.remove(0);
            self.queues.remove(&gone);
        }
        told
    }

    fn queue(&mut self, id: ItemId) -> Result<&mut Queue> {
        self.queues.get_mut(&id).ok_or(Error::NotFound(id))
    }

    pub(crate) fn get(&mut self, id: ItemId) -> Result<PlayQueue> {
        Ok(self.queue(id)?.told(id))
    }

    /// Remembers which entry plays, to tell with the queue.
    pub(crate) fn playing(&mut self, entry: ItemId) {
        let Some(id) = queue_of(entry) else {
            return;
        };
        if let Ok(queue) = self.queue(id) {
            if queue.position(entry).is_some() {
                queue.selected = Some(entry);
            }
        }
    }

    /// Mixes what comes after the entry that plays, or puts everything back
    /// in its own order.
    pub(crate) fn shuffle(&mut self, id: ItemId, shuffled: bool) -> Result<PlayQueue> {
        let queue = self.queue(id)?;
        if shuffled {
            queue.shuffle(queue.selected);
        } else {
            let order = queue.order.clone();
            queue.items.sort_by_key(|item| {
                order
                    .iter()
                    .position(|entry| Some(*entry) == item.play_queue_item_id)
                    .unwrap_or(usize::MAX)
            });
            queue.shuffled = false;
        }
        Ok(queue.told(id))
    }

    /// Puts `items` after the entry `after`, or at the end.
    pub(crate) fn add(&mut self, id: ItemId, items: Vec<Item>, after: Option<ItemId>) -> Result<PlayQueue> {
        let queue = self.queue(id)?;
        let at = after
            .and_then(|after| queue.position(after))
            .map_or(queue.items.len(), |position| position + 1);
        let added: Vec<Item> = items.into_iter().map(|item| queue.add(id, item)).collect();
        queue.items.splice(at..at, added);
        Ok(queue.told(id))
    }

    pub(crate) fn remove(&mut self, id: ItemId, entry: ItemId) -> Result<PlayQueue> {
        let queue = self.queue(id)?;
        if let Some(position) = queue.position(entry) {
            queue.items.remove(position);
            queue.order.retain(|other| *other != entry);
        }
        Ok(queue.told(id))
    }

    /// Puts an entry right after another, or in front of all.
    pub(crate) fn move_entry(&mut self, id: ItemId, entry: ItemId, after: Option<ItemId>) -> Result<PlayQueue> {
        let queue = self.queue(id)?;
        if let Some(position) = queue.position(entry) {
            let moved = queue.items.remove(position);
            let at = after
                .and_then(|after| queue.position(after))
                .map_or(0, |position| position + 1);
            queue.items.insert(at, moved);
        }
        Ok(queue.told(id))
    }
}

impl Queue {
    /// Mixes the entries; the entry `keep` goes first.
    fn shuffle(&mut self, keep: Option<ItemId>) {
        shuffle(&mut self.items);
        if let Some(position) = keep.and_then(|keep| self.position(keep)) {
            self.items.swap(0, position);
        }
        self.shuffled = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(count: u64) -> Vec<Item> {
        (1..=count)
            .map(|number| Item {
                rating_key: ItemId::from(number),
                ..Item::default()
            })
            .collect()
    }

    fn keys(queue: &PlayQueue) -> Vec<&'static str> {
        queue.items.iter().map(|item| item.rating_key.as_str()).collect()
    }

    #[test]
    fn starts_where_asked() {
        let mut queues = Queues::default();
        let queue = queues.create(items(4), Some(ItemId::from(3)), false);
        assert_eq!(keys(&queue), ["1", "2", "3", "4"]);
        assert_eq!(queue.selected_index(), Some(2));
        assert!(!queue.is_local());
    }

    #[test]
    fn shuffles_and_puts_back() {
        let mut queues = Queues::default();
        let queue = queues.create(items(30), Some(ItemId::from(7)), true);
        assert!(queue.shuffled);
        assert_eq!(queue.items[0].rating_key, ItemId::from(7));
        assert_eq!(queue.selected_index(), Some(0));
        assert_eq!(queue.items.len(), 30);

        let back = queues.shuffle(queue.id, false).unwrap();
        assert!(!back.shuffled);
        assert_eq!(back.items[6].rating_key, ItemId::from(7));
        assert_eq!(back.selected_index(), Some(6));
    }

    #[test]
    fn adds_moves_and_removes() {
        let mut queues = Queues::default();
        let queue = queues.create(items(3), None, false);
        let entry = |queue: &PlayQueue, index: usize| queue.items[index].play_queue_item_id.unwrap();
        let first = entry(&queue, 0);

        let added = queues.add(queue.id, items(5).split_off(4), Some(first)).unwrap();
        assert_eq!(keys(&added), ["1", "5", "2", "3"]);
        let at_end = queues.add(queue.id, items(4).split_off(3), None).unwrap();
        assert_eq!(keys(&at_end), ["1", "5", "2", "3", "4"]);

        let last = entry(&at_end, 4);
        let moved = queues.move_entry(queue.id, last, None).unwrap();
        assert_eq!(keys(&moved), ["4", "1", "5", "2", "3"]);
        let moved = queues.move_entry(queue.id, last, Some(first)).unwrap();
        assert_eq!(keys(&moved), ["1", "4", "5", "2", "3"]);

        let removed = queues.remove(queue.id, last).unwrap();
        assert_eq!(keys(&removed), ["1", "5", "2", "3"]);
        assert_eq!(queue_of(first), Some(queue.id));
        assert!(queues.get(ItemId::new("q99")).is_err());
    }
}
