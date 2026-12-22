//! A permutation built front to back. Window records move once, at the end.

const OPEN: usize = usize::MAX;

pub(super) struct Order {
    // Destination of each entry, or `OPEN` while its place is undecided.
    places: Vec<usize>,
    next: usize,
}

impl Order {
    pub(super) fn new(count: usize) -> Self {
        Self {
            places: vec![OPEN; count],
            next: 0,
        }
    }

    /// Assign the next position. An entry keeps the first one it receives.
    pub(super) fn place(&mut self, entry: usize) {
        if self.is_open(entry) {
            self.places[entry] = self.next;
            self.next += 1;
        }
    }

    pub(super) fn is_open(&self, entry: usize) -> bool {
        self.places[entry] == OPEN
    }

    pub(super) fn is_complete(&self) -> bool {
        self.next == self.places.len()
    }

    /// Undecided entries follow the others and keep their relative order.
    pub(super) fn apply<T>(mut self, items: &mut [T]) {
        for entry in 0..self.places.len() {
            self.place(entry);
        }
        for i in 0..self.places.len() {
            while self.places[i] != i {
                let target = self.places[i];
                items.swap(i, target);
                self.places.swap(i, target);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Order;

    #[test]
    fn first_placement_wins_and_open_entries_follow_in_order() {
        let mut items = ["a", "b", "c", "d", "e"];
        let mut order = Order::new(items.len());
        for entry in [3, 1, 3] {
            order.place(entry);
        }
        assert!(!order.is_open(1) && order.is_open(0));
        assert!(!order.is_complete());
        order.apply(&mut items);
        assert_eq!(items, ["d", "b", "a", "c", "e"]);
    }

    #[test]
    fn every_permutation_is_applied_exactly() {
        for count in [0, 1, 2, 7, 64, 65, 192] {
            // A stride coprime to each count visits every entry once.
            let source: Vec<_> = (0..count).map(|i| i * 11 % count).collect();
            let mut order = Order::new(count);
            for &entry in &source {
                order.place(entry);
            }
            assert!(order.is_complete());
            let mut items: Vec<_> = (0..count).collect();
            order.apply(&mut items);
            assert_eq!(items, source);
        }
    }
}
