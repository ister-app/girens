//! Play queues: the list of what plays next.

use serde::Deserialize;

use crate::model::Item;
use crate::ItemId;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayQueue {
    #[serde(rename = "playQueueID")]
    pub id: ItemId,
    /// `playQueueItemID` of the item to start with.
    #[serde(rename = "playQueueSelectedItemID")]
    pub selected_item_id: Option<ItemId>,
    #[serde(default, rename = "playQueueShuffled")]
    pub shuffled: bool,
    #[serde(default, rename = "Metadata")]
    pub items: Vec<Item>,
}

impl PlayQueue {
    /// Id of a queue that only exists in this application.
    pub const LOCAL: ItemId = ItemId::fixed("0");

    /// A queue the server does not know about, for playing offline copies.
    pub fn local(items: Vec<Item>) -> Self {
        Self {
            id: Self::LOCAL,
            selected_item_id: None,
            shuffled: false,
            items,
        }
    }

    /// Whether the server keeps this queue.
    pub fn is_local(&self) -> bool {
        self.id == Self::LOCAL
    }

    /// Position of the selected item in `items`.
    pub fn selected_index(&self) -> Option<usize> {
        let selected = self.selected_item_id?;
        self.items
            .iter()
            .position(|item| item.play_queue_item_id == Some(selected))
    }
}

/// Takes the entry at `index` out of `items`, unless it is the one at
/// `current`, which plays. Gives what was taken out and where `current`
/// comes to be.
pub fn remove_entry(items: &mut Vec<Item>, current: usize, index: usize) -> Option<(Item, usize)> {
    if index == current || index >= items.len() {
        return None;
    }
    let item = items.remove(index);
    Some((item, if index < current { current - 1 } else { current }))
}

/// Puts the entry at `from` of `items` where the one at `to` is. Gives
/// where `current` comes to be; nothing when nothing moves.
pub fn move_entry(items: &mut Vec<Item>, current: usize, from: usize, to: usize) -> Option<usize> {
    if from == to || from >= items.len() || to >= items.len() {
        return None;
    }
    let item = items.remove(from);
    items.insert(to, item);
    Some(if current == from {
        to
    } else {
        let left = if from < current { current - 1 } else { current };
        if to <= left {
            left + 1
        } else {
            left
        }
    })
}

/// Puts `item` in `items` at `index`, or at the end when there is no such
/// place. Gives where it came and where `current` comes to be.
pub fn insert_entry(items: &mut Vec<Item>, current: usize, index: usize, item: Item) -> (usize, usize) {
    let index = index.min(items.len());
    items.insert(index, item);
    (index, if index <= current && items.len() > 1 { current + 1 } else { current })
}

/// The entry the one at `from` comes right after when it goes to where
/// the one at `to` is: none for the front of all. Nothing when an entry
/// has no name the server knows, or when nothing moves.
pub fn entry_before(items: &[Item], from: usize, to: usize) -> Option<Option<ItemId>> {
    if from == to || from >= items.len() || to >= items.len() {
        return None;
    }
    if to == 0 {
        return Some(None);
    }
    // The moved one itself is not counted.
    let before = if to > from { to } else { to - 1 };
    Some(Some(items[before].play_queue_item_id?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(names: &[&str]) -> Vec<Item> {
        names
            .iter()
            .map(|name| Item {
                title: (*name).to_owned(),
                play_queue_item_id: Some(ItemId::new(name)),
                ..Item::default()
            })
            .collect()
    }

    fn names(items: &[Item]) -> String {
        items.iter().map(|item| item.title.as_str()).collect()
    }

    #[test]
    fn what_plays_keeps_its_place_when_another_is_taken_out() {
        let mut queue = items(&["a", "b", "c", "d"]);
        let (taken, current) = remove_entry(&mut queue, 2, 0).unwrap();
        assert_eq!((taken.title.as_str(), names(&queue).as_str(), current), ("a", "bcd", 1));
        let (_, current) = remove_entry(&mut queue, 1, 2).unwrap();
        assert_eq!((names(&queue).as_str(), current), ("bc", 1));
        // What plays stays, and so does what is not there.
        assert!(remove_entry(&mut queue, 1, 1).is_none());
        assert!(remove_entry(&mut queue, 1, 2).is_none());
    }

    #[test]
    fn what_plays_keeps_its_place_when_another_moves() {
        let mut queue = items(&["a", "b", "c", "d"]);
        assert_eq!(move_entry(&mut queue, 2, 3, 2), Some(3));
        assert_eq!(names(&queue), "abdc");
        let mut queue = items(&["a", "b", "c", "d"]);
        assert_eq!(move_entry(&mut queue, 2, 0, 2), Some(1));
        assert_eq!(names(&queue), "bcad");
        let mut queue = items(&["a", "b", "c", "d"]);
        assert_eq!(move_entry(&mut queue, 0, 3, 1), Some(0));
        assert_eq!(names(&queue), "adbc");
        // What plays itself goes along.
        assert_eq!(move_entry(&mut queue, 0, 0, 2), Some(2));
        assert_eq!(move_entry(&mut queue, 0, 1, 1), None);
        assert_eq!(move_entry(&mut queue, 0, 1, 4), None);
    }

    #[test]
    fn what_was_taken_out_goes_back_where_it_was() {
        let mut queue = items(&["a", "b", "c"]);
        let (taken, current) = remove_entry(&mut queue, 1, 0).unwrap();
        assert_eq!(insert_entry(&mut queue, current, 0, taken), (0, 1));
        assert_eq!(names(&queue), "abc");
        let (taken, current) = remove_entry(&mut queue, 1, 2).unwrap();
        // The queue may have become shorter meanwhile.
        assert_eq!(insert_entry(&mut queue, current, 7, taken), (2, 1));
        assert_eq!(names(&queue), "abc");
    }

    #[test]
    fn a_move_names_the_entry_it_comes_after() {
        let queue = items(&["a", "b", "c", "d"]);
        let after = |from, to| entry_before(&queue, from, to);
        assert_eq!(after(3, 1), Some(Some(ItemId::new("a"))));
        assert_eq!(after(1, 3), Some(Some(ItemId::new("d"))));
        assert_eq!(after(2, 0), Some(None));
        assert_eq!(after(2, 2), None);
        assert_eq!(after(2, 4), None);
    }
}
