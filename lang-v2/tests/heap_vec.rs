use {
    anchor_lang::{Error, ErrorCode, TryReserveError, TryReserveErrorKind, Vec},
    core::{alloc::Layout, cell::Cell},
};

#[test]
fn grows_and_preserves_elements_across_failed_reservation() {
    let mut values = Vec::with_capacity(2);
    values.extend_from_slice(&[10, 20]);
    values.push(30);
    assert_eq!(&*values, &[10, 20, 30]);

    let capacity = values.capacity();
    let error = values.try_reserve(usize::MAX).unwrap_err();
    assert_eq!(error.kind(), TryReserveErrorKind::CapacityOverflow);
    assert_eq!(Error::from(error), Error::ArithmeticOverflow);
    assert_eq!(values.capacity(), capacity);
    assert_eq!(values.pop(), Some(30));
    values.clear();
    assert!(values.is_empty());
    assert_eq!(values.capacity(), capacity);
    values.try_resize(2, 99).unwrap();
    assert_eq!(&*values, &[99, 99]);
}

#[test]
fn reserve_errors_distinguish_invalid_layouts_from_allocator_failure() {
    let error = Vec::<u64>::try_with_capacity(usize::MAX).unwrap_err();
    assert_eq!(error.kind(), TryReserveErrorKind::CapacityOverflow);

    let kind = TryReserveErrorKind::AllocError {
        layout: Layout::new::<u64>(),
    };
    let error = TryReserveError::from(kind);
    assert_eq!(error.kind(), kind);
    assert_eq!(
        Error::from(error),
        Error::from(ErrorCode::HeapAllocationFailed)
    );
}

#[test]
fn drops_initialized_values_after_growth_and_handles_zero_sized_elements() {
    struct CountDrop<'a>(&'a Cell<usize>);

    impl Drop for CountDrop<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    let drops = Cell::new(0);
    let mut values = Vec::with_capacity(1);
    values.push(CountDrop(&drops));
    values.push(CountDrop(&drops));
    assert_eq!(drops.get(), 0);
    values.truncate(1);
    assert_eq!(drops.get(), 1);
    values.push(CountDrop(&drops));
    let mut iter = values.into_iter();
    let first = iter.next().unwrap();
    drop(iter);
    assert_eq!(drops.get(), 2);
    drop(first);
    assert_eq!(drops.get(), 3);

    let mut units = Vec::new();
    units.push(());
    units.push(());
    assert_eq!(units.capacity(), usize::MAX);
    assert_eq!(units.pop(), Some(()));
    assert_eq!(units.as_slice(), &[()]);
    assert_eq!(units.into_iter().count(), 1);
    assert_eq!(Vec::<u8>::new().into_iter().count(), 0);
}

#[test]
fn orders_and_hashes_like_std_vec() {
    use std::{
        collections::{hash_map::DefaultHasher, BTreeSet, HashSet},
        hash::{Hash, Hasher},
    };

    fn hash_of<T: Hash + ?Sized>(value: &T) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    let cases: [&[u8]; 5] = [b"", b"a", b"ab", b"b", b"\xff"];
    for left in cases {
        for right in cases {
            assert_eq!(
                Vec::from(left).cmp(&Vec::from(right)),
                left.cmp(right),
                "{left:?} vs {right:?}"
            );
            assert_eq!(
                Vec::from(left).partial_cmp(&Vec::from(right)),
                left.partial_cmp(right)
            );
        }
        assert_eq!(hash_of(&Vec::from(left)), hash_of(&left.to_vec()));
        assert_eq!(hash_of(&Vec::from(left)), hash_of(left));
    }

    // Partial orders stay partial: NaN compares as unordered.
    assert_eq!(Vec::from([f64::NAN]).partial_cmp(&Vec::from([1.0])), None);

    let set: BTreeSet<Vec<u8>> = [&b"b"[..], b"a", b"ab", b"a"]
        .into_iter()
        .map(Vec::from)
        .collect();
    let sorted: std::vec::Vec<&[u8]> = set.iter().map(|v| v.as_slice()).collect();
    assert_eq!(sorted, [&b"a"[..], b"ab", b"b"]);

    let hashed: HashSet<Vec<u8>> = [&b"x"[..], b"y", b"x"].into_iter().map(Vec::from).collect();
    assert_eq!(hashed.len(), 2);
    assert!(hashed.contains(&Vec::from(&b"y"[..])));
}

#[test]
// The references and the empty-array comparison are deliberate: they exercise
// the `&[U]` / `&mut [U]` impls and inference of `[]` against them.
#[allow(clippy::op_ref, clippy::comparison_to_empty)]
fn compares_with_slices_arrays_and_std_vecs() {
    let mut values = Vec::from([1u8, 2, 3]);
    let mut array = [1u8, 2, 3];

    assert!(values == [1, 2, 3]);
    assert!(values == &[1, 2, 3]);
    assert!(values == array[..]);
    assert!(values == &array[..]);
    assert!(values == &mut array[..]);
    assert!(array[..] == values);
    assert!(&array[..] == values);
    assert!(&mut array[..] == values);
    assert!(values == std::vec![1, 2, 3]);
    assert!(std::vec![1, 2, 3] == values);
    assert!(values != [1, 2]);
    assert!(values != &[1, 2, 4][..]);
    assert!(values != std::vec![1, 2, 3, 4]);

    // Element types only need to compare with each other.
    let strings = Vec::from(["a", "b"]);
    let owned: std::vec::Vec<String> = std::vec!["a".into(), "b".into()];
    assert!(owned == strings);

    values.clear();
    assert!(values == []);
}

#[test]
fn converts_from_std_vec_without_reallocating() {
    #[repr(align(64))]
    struct CountDrop<'a>(&'a Cell<usize>);

    impl Drop for CountDrop<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    let drops = Cell::new(0);
    let mut original = std::vec::Vec::with_capacity(4);
    original.push(CountDrop(&drops));
    let pointer = original.as_ptr();
    let mut converted = Vec::from(original);
    assert_eq!(converted.as_ptr(), pointer);
    assert_eq!(converted.len(), 1);
    assert_eq!(converted.capacity(), 4);
    assert_eq!(drops.get(), 0);
    // Growing reallocates through the same allocator std allocated with.
    for _ in 0..8 {
        converted.push(CountDrop(&drops));
    }
    drop(converted);
    assert_eq!(drops.get(), 9);

    let empty = Vec::from(std::vec::Vec::<u64>::new());
    assert_eq!(empty.capacity(), 0);
    assert!(empty.is_empty());
    let units = Vec::from(std::vec![(), ()]);
    assert_eq!(units.len(), 2);
    assert_eq!(units.capacity(), usize::MAX);

    // Round trip keeps the same buffer.
    let original = std::vec![7u32; 3];
    let pointer = original.as_ptr();
    let round_trip = Vec::from(original).into_vec();
    assert_eq!(round_trip.as_ptr(), pointer);
    assert_eq!(round_trip, [7, 7, 7]);
}

#[test]
fn inserts_and_removes_at_any_index() {
    let mut values = Vec::new();
    values.insert(0, 2);
    values.insert(0, 0);
    values.insert(1, 1);
    values.insert(3, 3);
    assert_eq!(&*values, &[0, 1, 2, 3]);

    // Inserting at capacity grows the buffer.
    let mut full = Vec::with_capacity(2);
    full.extend_from_slice(&[1, 3]);
    full.insert(1, 2);
    assert_eq!(&*full, &[1, 2, 3]);
    assert!(full.try_insert(3, 4).is_ok());
    assert_eq!(&*full, &[1, 2, 3, 4]);

    assert_eq!(values.remove(1), 1);
    assert_eq!(values.remove(2), 3);
    assert_eq!(values.remove(0), 0);
    assert_eq!(&*values, &[2]);
    assert_eq!(values.remove(0), 2);
    assert!(values.is_empty());

    // Zero-sized elements shift no bytes but still count.
    let mut units = Vec::from([(), ()]);
    units.insert(1, ());
    units.remove(0);
    assert_eq!(units.len(), 2);
}

#[test]
fn try_insert_returns_the_value_and_keeps_the_vector_when_allocation_fails() {
    // A zero-sized vector at the maximum length cannot grow by one more.
    let mut units = Vec::<()>::new();
    // SAFETY: zero-sized elements need no initialization or storage.
    unsafe { units.set_len(usize::MAX) };
    assert_eq!(units.try_insert(0, ()), Err(()));
    assert_eq!(units.len(), usize::MAX);
    // SAFETY: shrinking to zero excludes elements that need no drop.
    unsafe { units.set_len(0) };
}

#[test]
#[should_panic(expected = "insertion index (is 2) should be <= len (is 1)")]
fn insert_past_len_panics() {
    Vec::from([1]).insert(2, 0);
}

#[test]
#[should_panic(expected = "removal index (is 1) should be < len (is 1)")]
fn remove_past_end_panics() {
    Vec::from([1]).remove(1);
}

#[test]
fn insert_and_remove_move_owned_values_without_extra_drops() {
    struct CountDrop<'a>(u8, &'a Cell<usize>);

    impl Drop for CountDrop<'_> {
        fn drop(&mut self) {
            self.1.set(self.1.get() + 1);
        }
    }

    let drops = Cell::new(0);
    let mut values = Vec::new();
    for id in [0, 2] {
        values.push(CountDrop(id, &drops));
    }
    values.insert(1, CountDrop(1, &drops));
    let removed = values.remove(0);
    assert_eq!(removed.0, 0);
    assert_eq!(drops.get(), 0);
    drop(removed);
    assert_eq!(drops.get(), 1);
    assert_eq!(
        values.iter().map(|v| v.0).collect::<std::vec::Vec<_>>(),
        [1, 2]
    );
    drop(values);
    assert_eq!(drops.get(), 3);
}

#[test]
fn retain_keeps_order_and_drops_the_rest_once() {
    struct CountDrop<'a>(u8, &'a Cell<usize>);

    impl Drop for CountDrop<'_> {
        fn drop(&mut self) {
            self.1.set(self.1.get() + 1);
        }
    }

    let drops = Cell::new(0);
    let mut values: Vec<_> = (0..8).map(|id| CountDrop(id, &drops)).collect();
    values.retain(|value| value.0 % 3 != 0);
    assert_eq!(
        values.iter().map(|v| v.0).collect::<std::vec::Vec<_>>(),
        [1, 2, 4, 5, 7]
    );
    assert_eq!(drops.get(), 3);
    drop(values);
    assert_eq!(drops.get(), 8);

    let mut numbers = Vec::from([1, 2, 3, 4, 5]);
    numbers.retain_mut(|n| {
        *n *= 10;
        *n > 20
    });
    assert_eq!(&*numbers, &[30, 40, 50]);

    numbers.retain(|_| false);
    assert!(numbers.is_empty());
}

#[test]
fn retain_panicking_predicate_drops_every_element_once() {
    struct CountDrop<'a>(u8, &'a Cell<usize>);

    impl Drop for CountDrop<'_> {
        fn drop(&mut self) {
            self.1.set(self.1.get() + 1);
        }
    }

    let drops = Cell::new(0);
    let mut values: Vec<_> = (0..5).map(|id| CountDrop(id, &drops)).collect();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        values.retain(|value| {
            assert!(value.0 != 3, "predicate panicked");
            value.0 % 2 == 0
        });
    }));
    assert!(result.is_err());
    assert_eq!(drops.get(), 0);
    assert_eq!(values.len(), 5);
    drop(values);
    assert_eq!(drops.get(), 5);
}

#[test]
fn growth_starts_at_a_minimum_capacity_like_std() {
    let mut bytes = Vec::<u8>::new();
    bytes.push(1);
    assert_eq!(bytes.capacity(), 8);

    let mut words = Vec::<u64>::new();
    let capacities: std::vec::Vec<_> = (0..9)
        .map(|n| {
            words.push(n);
            words.capacity()
        })
        .collect();
    assert_eq!(capacities, [4, 4, 4, 4, 8, 8, 8, 8, 16]);

    let mut large = Vec::<[u8; 2048]>::new();
    large.push([0; 2048]);
    assert_eq!(large.capacity(), 1);
    large.push([0; 2048]);
    assert_eq!(large.capacity(), 2);

    // Requests above the minimum are honoured exactly on first growth.
    let mut extended = Vec::<u64>::new();
    extended.extend_from_slice(&[0; 10]);
    assert_eq!(extended.capacity(), 10);

    // Explicit capacities stay exact; growth from them still respects it.
    let mut exact = Vec::<u64>::with_capacity(1);
    assert_eq!(exact.capacity(), 1);
    exact.extend_from_slice(&[1, 2]);
    assert_eq!(exact.capacity(), 4);

    // Each case matches std's growth for the same operations.
    let mut std_words = std::vec::Vec::<u64>::new();
    let std_capacities: std::vec::Vec<_> = (0..9)
        .map(|n| {
            std_words.push(n);
            std_words.capacity()
        })
        .collect();
    assert_eq!(capacities, std_capacities);
}

#[test]
fn dedup_removes_only_consecutive_duplicates() {
    let mut values = Vec::from([1, 1, 2, 2, 1]);
    values.dedup();
    assert_eq!(values.as_slice(), &[1, 2, 1]);
}

#[test]
fn converts_to_std_vec_without_reallocating() {
    #[repr(align(64))]
    struct CountDrop<'a>(&'a Cell<usize>);

    impl Drop for CountDrop<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    let drops = Cell::new(0);
    let mut values = Vec::with_capacity(4);
    values.push(CountDrop(&drops));
    let pointer = values.as_ptr();
    let mut converted = values.into_vec();
    assert_eq!(converted.as_ptr(), pointer);
    assert_eq!(converted.len(), 1);
    assert_eq!(converted.capacity(), 4);
    assert_eq!(drops.get(), 0);
    converted.reserve_exact(8);
    drop(converted);
    assert_eq!(drops.get(), 1);

    let empty = Vec::<u8>::new().into_vec();
    assert_eq!(empty.capacity(), 0);
    let units: std::vec::Vec<_> = Vec::from([(), ()]).into();
    assert_eq!(units.len(), 2);
    assert_eq!(units.capacity(), usize::MAX);
}
