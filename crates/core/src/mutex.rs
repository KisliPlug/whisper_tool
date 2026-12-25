//! Locks that outlive a panic.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Locks the data although another thread may have panicked while it held the lock.
///
/// Only for data that is complete at any moment, for example because it is replaced in one step.
pub fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    #[test]
    fn a_panic_of_another_thread_does_no_harm() {
        let number = Mutex::new(1);
        thread::scope(|scope| {
            let crash = scope.spawn(|| {
                *lock(&number) = 2;
                let _guard = lock(&number);
                panic!("expected in this test");
            });
            crash.join().unwrap_err();
        });
        assert!(number.is_poisoned());
        assert_eq!(*lock(&number), 2);
    }
}
