use std::collections::HashMap;

use metric_doris::{CancelHandle, Error};
use uuid::Uuid;

pub(crate) const CAPACITY: usize = 2;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Admission {
    Blocked,
    Duplicate,
    Busy,
}

#[derive(Default)]
pub(crate) struct Registry {
    active: HashMap<Uuid, Job>,
    blocked: bool,
}

struct Job {
    handle: CancelHandle,
    cancelled: bool,
}

impl Registry {
    pub(crate) fn active(&self, id: Uuid) -> bool {
        self.active.contains_key(&id)
    }

    pub(crate) fn count(&self) -> usize {
        self.active.len()
    }

    pub(crate) fn blocked(&self) -> bool {
        self.blocked
    }

    pub(crate) fn register(&mut self, id: Uuid, handle: CancelHandle) -> Result<(), Admission> {
        if self.blocked {
            return Err(Admission::Blocked);
        }
        if self.active.contains_key(&id) {
            return Err(Admission::Duplicate);
        }
        if self.active.len() >= CAPACITY {
            return Err(Admission::Busy);
        }
        self.active.insert(
            id,
            Job {
                handle,
                cancelled: false,
            },
        );
        Ok(())
    }

    pub(crate) fn cancel(&mut self, id: Uuid) -> bool {
        let Some(job) = self.active.get_mut(&id) else {
            return false;
        };
        job.cancelled = true;
        job.handle.cancel();
        true
    }

    pub(crate) fn finish<T>(
        &mut self,
        id: Uuid,
        result: Option<Result<T, Error>>,
    ) -> Option<Result<T, Error>> {
        let job = self.active.remove(&id)?;
        match result {
            None | Some(Err(Error::CancelUnconfirmed)) => {
                self.blocked = true;
                result
            }
            _ if job.cancelled => Some(Err(Error::Cancelled)),
            _ => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use metric_doris::control;

    #[test]
    fn cancellation_keeps_slot() {
        let mut registry = Registry::default();
        let first = Uuid::from_u128(1);
        let second = Uuid::from_u128(2);
        let third = Uuid::from_u128(3);
        assert!(!registry.cancel(first));
        assert_eq!(registry.register(first, control().0), Ok(()));
        assert_eq!(registry.register(second, control().0), Ok(()));
        assert!(registry.cancel(first));
        assert!(registry.cancel(first));
        assert_eq!(
            registry.register(first, control().0),
            Err(Admission::Duplicate)
        );
        assert_eq!(registry.register(third, control().0), Err(Admission::Busy));
        assert_eq!(
            registry.finish(first, Some(Ok(()))),
            Some(Err(Error::Cancelled))
        );
        assert!(!registry.cancel(first));
        assert_eq!(registry.register(third, control().0), Ok(()));
        assert_eq!(registry.finish(second, Some(Ok(42))), Some(Ok(42)));
        assert!(!registry.cancel(second));
    }

    #[test]
    fn failure_blocks_registry() {
        for result in [None, Some(Err::<(), _>(Error::CancelUnconfirmed))] {
            let mut registry = Registry::default();
            let id = Uuid::from_u128(1);
            assert_eq!(registry.register(id, control().0), Ok(()));
            assert!(registry.cancel(id));
            let expected = result.as_ref().map(|_| Err(Error::CancelUnconfirmed));
            assert_eq!(registry.finish(id, result), expected);
            assert_eq!(registry.register(id, control().0), Err(Admission::Blocked));
        }
    }
}
