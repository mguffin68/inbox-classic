//! Ranks: the place of an item in a list the user orders (accounts, rules), kept a gap apart so that moving one
//! changes only its own rank. Settings sync carries each item's rank on its own, so two computers moving different
//! items both keep their moves, and an item added or removed leaves the others where they are.

/// The room left between two ranks
pub(crate) const RANK_GAP: i64 = 1024;

/// The ranks to write for item `id` of `order` (ids and ranks, in order) to stand at `index` (past the end, last):
/// its own rank alone, one between its new neighbours', or every item's spread out again when there is no room
/// between them; none when it is there already. None when `id` is not in `order`.
pub(crate) fn moved(order: &[(i64, i64)], id: i64, index: usize) -> Option<Vec<(i64, i64)>> {
    let mut order = order.to_vec();
    let at = order.iter().position(|&(item, _)| item == id)?;
    let item = order.remove(at);
    let index = index.min(order.len());
    if index == at {
        return Some(Vec::new());
    }
    let before = index.checked_sub(1).map(|i| order[i].1);
    let after = order.get(index).map(|&(_, rank)| rank);
    let rank = match (before, after) {
        (Some(before), Some(after)) if after.checked_sub(before).is_some_and(|room| room >= 2) => {
            Some(before + (after - before) / 2)
        }
        (Some(before), None) => before.checked_add(RANK_GAP),
        (None, Some(after)) => after.checked_sub(RANK_GAP),
        // no room (alone it is never moved)
        _ => None,
    };
    if let Some(rank) = rank {
        return Some(vec![(id, rank)]);
    }
    order.insert(index, item);
    Some(
        order
            .iter()
            .zip(1..)
            .map(|(&(item, _), at)| (item, at * RANK_GAP))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_ranks_only_the_item_moved_while_there_is_room() {
        let order = [(1, 1024), (2, 2048), (3, 3072)];
        assert_eq!(moved(&order, 3, 0), Some(vec![(3, 0)]), "first: a gap before the first");
        assert_eq!(moved(&order, 1, 9), Some(vec![(1, 4096)]), "last: a gap after the last");
        assert_eq!(moved(&order, 3, 1), Some(vec![(3, 1536)]), "between: halfway");
        assert_eq!(moved(&order, 2, 1), Some(Vec::new()), "where it is");
        assert_eq!(moved(&order, 9, 0), None);
        // no room: all spread out again, in the order asked
        let tight = [(1, 1), (2, 2), (3, 3)];
        assert_eq!(moved(&tight, 3, 1), Some(vec![(1, 1024), (3, 2048), (2, 3072)]));
        // ranks from elsewhere at the ends of what an i64 holds: no overflow, spread out again
        let wide = [(1, i64::MIN), (2, i64::MAX)];
        assert_eq!(moved(&wide, 2, 0), Some(vec![(2, 1024), (1, 2048)]));
        assert_eq!(moved(&wide, 1, 2), Some(vec![(2, 1024), (1, 2048)]));
    }
}
