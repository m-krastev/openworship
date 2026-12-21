//! `Mutex` and `RwLock` that never stay poisoned.
//!
//! With std's locks, a panic while one is held (a bug in one request handler) marks it
//! poisoned, and every later `lock().unwrap()` panics too: one bad request during a service
//! would leave every screen and console failing until OpenWorship is restarted. These wrappers
//! hand out the lock after such a panic as usual (what was being changed may be half done, which
//! is far better than a dead server), so existing `lock().unwrap()` calls can't wedge it.
//! They keep std's signatures (`LockResult`, std guards, so `Condvar` works with them); the
//! result is simply never an error.

use std::sync::{LockResult, MutexGuard, RwLockReadGuard, RwLockWriteGuard};

#[derive(Default)]
pub struct Mutex<T: ?Sized>(std::sync::Mutex<T>);

impl<T> Mutex<T> {
    pub const fn new(value: T) -> Self {
        Self(std::sync::Mutex::new(value))
    }

    #[allow(dead_code)]
    pub fn into_inner(self) -> LockResult<T> {
        Ok(self.0.into_inner().unwrap_or_else(|e| e.into_inner()))
    }
}

impl<T: ?Sized> Mutex<T> {
    pub fn lock(&self) -> LockResult<MutexGuard<'_, T>> {
        Ok(self.0.lock().unwrap_or_else(|e| {
            self.0.clear_poison();
            e.into_inner()
        }))
    }

    #[allow(dead_code)]
    pub fn get_mut(&mut self) -> LockResult<&mut T> {
        Ok(self.0.get_mut().unwrap_or_else(|e| e.into_inner()))
    }
}

impl<T: ?Sized + std::fmt::Debug> std::fmt::Debug for Mutex<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Default)]
pub struct RwLock<T: ?Sized>(std::sync::RwLock<T>);

impl<T> RwLock<T> {
    pub const fn new(value: T) -> Self {
        Self(std::sync::RwLock::new(value))
    }
}

impl<T: ?Sized> RwLock<T> {
    pub fn read(&self) -> LockResult<RwLockReadGuard<'_, T>> {
        Ok(self.0.read().unwrap_or_else(|e| {
            self.0.clear_poison();
            e.into_inner()
        }))
    }

    pub fn write(&self) -> LockResult<RwLockWriteGuard<'_, T>> {
        Ok(self.0.write().unwrap_or_else(|e| {
            self.0.clear_poison();
            e.into_inner()
        }))
    }
}

impl<T: ?Sized + std::fmt::Debug> std::fmt::Debug for RwLock<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_panic_while_locked_does_not_wedge_the_lock() {
        let m = Arc::new(Mutex::new(vec![1]));
        let m2 = Arc::clone(&m);
        let _ = std::thread::spawn(move || {
            let mut g = m2.lock().unwrap();
            g.push(2);
            panic!("bug in a handler");
        })
        .join();
        assert_eq!(*m.lock().unwrap(), vec![1, 2]);
        m.lock().unwrap().push(3);
        assert_eq!(m.lock().unwrap().len(), 3);

        let l = Arc::new(RwLock::new(0));
        let l2 = Arc::clone(&l);
        let _ = std::thread::spawn(move || {
            *l2.write().unwrap() = 5;
            panic!("bug");
        })
        .join();
        assert_eq!(*l.read().unwrap(), 5);
        *l.write().unwrap() = 6;
        assert_eq!(*l.read().unwrap(), 6);
    }

    #[test]
    fn works_with_a_condvar() {
        let pair = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let p2 = Arc::clone(&pair);
        std::thread::spawn(move || {
            *p2.0.lock().unwrap() = true;
            p2.1.notify_one();
        });
        let mut ready = pair.0.lock().unwrap();
        while !*ready {
            ready = pair.1.wait(ready).unwrap_or_else(|e| e.into_inner());
        }
        assert!(*ready);
    }
}
