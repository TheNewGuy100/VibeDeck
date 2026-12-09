//! Edits of the queue that a controller may ask for: remove, move, and the check that precedes playing an item.
//!
//! Pure, on any list of items with an id, so the rules are tested without a player. An item is named by its
//! position and its id together; if the queue moved since the sender looked, they no longer agree and the request
//! is refused as stale instead of touching another item. The item that is playing is never removed or moved.

use super::protocol::{Place, Refusal};

pub trait Identified {
    fn item_id(&self) -> &str;
}

impl Identified for crate::audio::NativeTrackSnapshot {
    fn item_id(&self) -> &str {
        &self.id
    }
}

/// The item at `position` is the one with `id`.
pub fn check_item<T: Identified>(queue: &[T], position: usize, id: &str) -> Result<(), Refusal> {
    match queue.get(position) {
        Some(item) if item.item_id() == id => Ok(()),
        _ => Err(Refusal::StaleTrack),
    }
}

/// `current` is the index of what is playing; it follows the queue as items go and move around it.
pub fn remove<T: Identified>(queue: &mut Vec<T>, current: &mut usize, position: usize, id: &str) -> Result<bool, Refusal> {
    if *current >= queue.len() {
        return Err(Refusal::NothingPlaying);
    }
    check_item(queue, position, id)?;
    if position == *current {
        return Err(Refusal::IsCurrent);
    }
    queue.remove(position);
    if position < *current {
        *current -= 1;
    }
    Ok(true)
}

/// `to` is where the item ends up; past the end it means the end. Returns whether anything changed.
pub fn move_item<T: Identified>(queue: &mut Vec<T>, current: &mut usize, position: usize, id: &str, to: usize) -> Result<bool, Refusal> {
    if *current >= queue.len() {
        return Err(Refusal::NothingPlaying);
    }
    check_item(queue, position, id)?;
    if position == *current {
        return Err(Refusal::IsCurrent);
    }
    let to = to.min(queue.len() - 1);
    if to == position {
        return Ok(false);
    }
    let item = queue.remove(position);
    if position < *current {
        *current -= 1;
    }
    queue.insert(to, item);
    if to <= *current {
        *current += 1;
    }
    Ok(true)
}

/// Puts `item` right after the one that is playing, or at the end. An item that is in the queue already is not added
/// twice: "next" brings that one up to the place after the current item, and "end" refuses it.
pub fn insert<T: Identified>(queue: &mut Vec<T>, current: &mut usize, item: T, place: Place) -> Result<bool, Refusal> {
    if *current >= queue.len() {
        return Err(Refusal::NothingPlaying);
    }
    if let Some(at) = queue.iter().position(|queued| queued.item_id() == item.item_id()) {
        if place == Place::End || at == *current {
            return Err(Refusal::AlreadyQueued);
        }
        if at == *current + 1 {
            return Ok(false);
        }
        let moved = queue.remove(at);
        if at < *current {
            *current -= 1;
        }
        queue.insert(*current + 1, moved);
        return Ok(true);
    }
    match place {
        Place::Next => queue.insert(*current + 1, item),
        Place::End => queue.push(item),
    }
    Ok(true)
}

/// Adds a list, in the order given: after the current item or at the end. What is in the queue already (or twice in
/// the list) is skipped; if nothing is left to add, the list is refused as already queued.
pub fn insert_many<T: Identified>(queue: &mut Vec<T>, current: &mut usize, items: Vec<T>, place: Place) -> Result<bool, Refusal> {
    if *current >= queue.len() {
        return Err(Refusal::NothingPlaying);
    }
    let mut seen: std::collections::HashSet<String> = queue.iter().map(|queued| queued.item_id().to_string()).collect();
    let fresh: Vec<T> = items.into_iter().filter(|item| seen.insert(item.item_id().to_string())).collect();
    if fresh.is_empty() {
        return Err(Refusal::AlreadyQueued);
    }
    match place {
        Place::Next => {
            let at = *current + 1;
            queue.splice(at..at, fresh);
        }
        Place::End => queue.extend(fresh),
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    struct Item(&'static str);

    impl Identified for Item {
        fn item_id(&self) -> &str {
            self.0
        }
    }

    fn queue() -> Vec<Item> {
        vec![Item("a"), Item("b"), Item("c"), Item("d")]
    }

    fn ids(queue: &[Item]) -> String {
        queue.iter().map(|i| i.0).collect()
    }

    #[test]
    fn an_item_is_named_by_position_and_id_together() {
        let q = queue();
        assert_eq!(check_item(&q, 2, "c"), Ok(()));
        assert_eq!(check_item(&q, 2, "b"), Err(Refusal::StaleTrack));
        assert_eq!(check_item(&q, 9, "c"), Err(Refusal::StaleTrack));
        assert_eq!(check_item(&q, usize::MAX, "a"), Err(Refusal::StaleTrack));
        assert_eq!(check_item::<Item>(&[], 0, "a"), Err(Refusal::StaleTrack));
    }

    #[test]
    fn removing_keeps_the_current_item_current() {
        let (mut q, mut at) = (queue(), 1); // b is playing
        assert_eq!(remove(&mut q, &mut at, 0, "a"), Ok(true));
        assert_eq!((ids(&q).as_str(), at), ("bcd", 0));
        assert_eq!(remove(&mut q, &mut at, 2, "d"), Ok(true));
        assert_eq!((ids(&q).as_str(), at), ("bc", 0));
    }

    #[test]
    fn the_item_that_is_playing_is_not_removed() {
        let (mut q, mut at) = (queue(), 1);
        assert_eq!(remove(&mut q, &mut at, 1, "b"), Err(Refusal::IsCurrent));
        assert_eq!((ids(&q).as_str(), at), ("abcd", 1));
    }

    #[test]
    fn a_stale_removal_touches_nothing() {
        let (mut q, mut at) = (queue(), 1);
        assert_eq!(remove(&mut q, &mut at, 2, "x"), Err(Refusal::StaleTrack));
        assert_eq!(remove(&mut q, &mut at, 7, "c"), Err(Refusal::StaleTrack));
        assert_eq!((ids(&q).as_str(), at), ("abcd", 1));
    }

    #[test]
    fn moving_keeps_the_current_item_current_from_either_side() {
        // a before the current one goes after it
        let (mut q, mut at) = (queue(), 1);
        assert_eq!(move_item(&mut q, &mut at, 0, "a", 3), Ok(true));
        assert_eq!((ids(&q).as_str(), at), ("bcda", 0));
        // d after the current one goes before it
        let (mut q, mut at) = (queue(), 1);
        assert_eq!(move_item(&mut q, &mut at, 3, "d", 0), Ok(true));
        assert_eq!((ids(&q).as_str(), at), ("dabc", 2));
        // moving within the same side leaves it where it was
        let (mut q, mut at) = (queue(), 0);
        assert_eq!(move_item(&mut q, &mut at, 1, "b", 3), Ok(true));
        assert_eq!((ids(&q).as_str(), at), ("acdb", 0));
        // to the slot right after the current one
        let (mut q, mut at) = (queue(), 0);
        assert_eq!(move_item(&mut q, &mut at, 3, "d", 1), Ok(true));
        assert_eq!((ids(&q).as_str(), at), ("adbc", 0));
    }

    #[test]
    fn moving_past_the_end_means_the_end_and_in_place_is_no_change() {
        let (mut q, mut at) = (queue(), 0);
        assert_eq!(move_item(&mut q, &mut at, 1, "b", 4_000_000), Ok(true));
        assert_eq!(ids(&q), "acdb");
        assert_eq!(move_item(&mut q, &mut at, 3, "b", 99), Ok(false));
        assert_eq!(ids(&q), "acdb");
    }

    #[test]
    fn the_item_that_is_playing_is_not_moved_and_stale_moves_touch_nothing() {
        let (mut q, mut at) = (queue(), 2);
        assert_eq!(move_item(&mut q, &mut at, 2, "c", 0), Err(Refusal::IsCurrent));
        assert_eq!(move_item(&mut q, &mut at, 1, "z", 0), Err(Refusal::StaleTrack));
        assert_eq!((ids(&q).as_str(), at), ("abcd", 2));
    }

    #[test]
    fn with_nothing_playing_nothing_is_edited() {
        let mut q = queue();
        for mut at in [4usize, 99, usize::MAX] {
            assert_eq!(remove(&mut q, &mut at, 0, "a"), Err(Refusal::NothingPlaying));
            assert_eq!(move_item(&mut q, &mut at, 0, "a", 1), Err(Refusal::NothingPlaying));
        }
        assert_eq!(ids(&q), "abcd");
        let (mut empty, mut at): (Vec<Item>, usize) = (vec![], 0);
        assert_eq!(remove(&mut empty, &mut at, 0, "a"), Err(Refusal::NothingPlaying));
    }

    #[test]
    fn whatever_is_asked_the_queue_keeps_its_items_and_the_current_one() {
        // A little of everything, checked against the rule that matters: same items, same one playing.
        let mut seed = 12345u64;
        let mut next = move |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as usize) % n
        };
        let names = ["a", "b", "c", "d", "e", "f", "g"];
        let mut q: Vec<Item> = names.iter().map(|n| Item(n)).collect();
        let mut at = 3usize;
        for _ in 0..2_000 {
            let playing = q[at].0;
            let (position, to) = (next(9), next(9));
            let id = q.get(position).map_or("zz", |i| i.0);
            let before: Vec<&str> = { let mut v: Vec<&str> = q.iter().map(|i| i.0).collect(); v.sort(); v };
            if next(2) == 0 {
                let _ = move_item(&mut q, &mut at, position, id, to);
                let mut after: Vec<&str> = q.iter().map(|i| i.0).collect();
                after.sort();
                assert_eq!(before, after, "a move never adds or drops an item");
            } else if q.len() > 3 {
                let _ = remove(&mut q, &mut at, position, id);
            }
            assert_eq!(q[at].0, playing, "the item that plays stays the one that plays");
        }
    }

    #[test]
    fn an_added_item_goes_after_the_current_one_or_to_the_end_and_never_twice() {
        let mut q = queue();
        let mut current = 1;
        let before = q.len();
        assert_eq!(insert(&mut q, &mut current, Item("new1"), Place::Next), Ok(true));
        assert_eq!((q[2].0, current, q.len()), ("new1", 1, before + 1));
        assert_eq!(insert(&mut q, &mut current, Item("new2"), Place::End), Ok(true));
        assert_eq!(q.last().unwrap().0, "new2");
        assert_eq!(insert(&mut q, &mut current, Item("new1"), Place::End), Err(Refusal::AlreadyQueued));
        // "next" for what is in the queue brings it up, whether it was behind or before the current item.
        let last = q.last().unwrap().0;
        assert_eq!(insert(&mut q, &mut current, Item(last), Place::Next), Ok(true));
        assert_eq!((q[current + 1].0, q[current].0 == "new1"), (last, false));
        assert_eq!(insert(&mut q, &mut current, Item(last), Place::Next), Ok(false));
        let before = q[0].0;
        let playing = q[current].0;
        assert_eq!(insert(&mut q, &mut current, Item(before), Place::Next), Ok(true));
        assert_eq!((q[current].0, q[current + 1].0), (playing, before));
        assert_eq!(insert(&mut q, &mut current, Item(playing), Place::Next), Err(Refusal::AlreadyQueued));
        let mut empty: Vec<Item> = vec![];
        let mut at = 0;
        assert_eq!(insert(&mut empty, &mut at, Item("x"), Place::End), Err(Refusal::NothingPlaying));
    }

    #[test]
    fn a_list_goes_in_order_and_skips_what_is_there() {
        let mut q = queue();
        let mut current = 0;
        let existing = q[1].0;
        assert_eq!(insert_many(&mut q, &mut current, vec![Item("n1"), Item(existing), Item("n2"), Item("n1")], Place::Next), Ok(true));
        assert_eq!((q[1].0, q[2].0, q[current].0 == "n1"), ("n1", "n2", false));
        assert_eq!(insert_many(&mut q, &mut current, vec![Item("e1"), Item("e2")], Place::End), Ok(true));
        assert_eq!((q[q.len() - 2].0, q[q.len() - 1].0), ("e1", "e2"));
        assert_eq!(insert_many(&mut q, &mut current, vec![Item("e1")], Place::End), Err(Refusal::AlreadyQueued));
        let mut empty: Vec<Item> = vec![];
        let mut at = 0;
        assert_eq!(insert_many(&mut empty, &mut at, vec![Item("x")], Place::End), Err(Refusal::NothingPlaying));
    }
}
