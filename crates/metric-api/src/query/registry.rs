use std::collections::HashMap;

use metric_doris::{CancelHandle, Error};
use uuid::Uuid;

pub(crate) const CAPACITY: usize = 2;

/// 不绑定提交方的占位摘要。受管路径（`catalog::managed`）的所有权由 metric-catalog
/// 会话授权负责，这里只占位，保持既有行为不变。
pub(crate) const UNBOUND: [u8; 32] = [0; 32];

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Admission {
    Blocked,
    Duplicate,
    Busy,
}

/// 取消请求的结果。非提交方的请求与未知任务同样对外返回 404，避免暴露他人任务是否存在。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Cancellation {
    NotFound,
    Forbidden,
    Accepted,
}

#[derive(Default)]
pub(crate) struct Registry {
    active: HashMap<Uuid, Job>,
    blocked: bool,
}

struct Job {
    handle: CancelHandle,
    cancelled: bool,
    owner: [u8; 32],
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

    pub(crate) fn register(
        &mut self,
        id: Uuid,
        handle: CancelHandle,
        owner: [u8; 32],
    ) -> Result<(), Admission> {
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
                owner,
            },
        );
        Ok(())
    }

    /// 只允许提交该任务的令牌摘要取消；其余一律拒绝且不触碰任务状态。
    pub(crate) fn cancel(&mut self, id: Uuid, owner: [u8; 32]) -> Cancellation {
        let Some(job) = self.active.get_mut(&id) else {
            return Cancellation::NotFound;
        };
        if job.owner != owner {
            return Cancellation::Forbidden;
        }
        job.cancelled = true;
        job.handle.cancel();
        Cancellation::Accepted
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
    use sha2::{Digest, Sha256};

    fn owner(seed: &str) -> [u8; 32] {
        Sha256::digest(seed).into()
    }

    const SUBMITTER: &str = "submitter-token";
    const OTHER: &str = "other-token";

    #[test]
    fn cancellation_keeps_slot() {
        let mut registry = Registry::default();
        let first = Uuid::from_u128(1);
        let second = Uuid::from_u128(2);
        let third = Uuid::from_u128(3);
        let submitter = owner(SUBMITTER);
        assert_eq!(registry.cancel(first, submitter), Cancellation::NotFound);
        assert_eq!(registry.register(first, control().0, submitter), Ok(()));
        assert_eq!(registry.register(second, control().0, submitter), Ok(()));
        assert_eq!(registry.cancel(first, submitter), Cancellation::Accepted);
        assert_eq!(registry.cancel(first, submitter), Cancellation::Accepted);
        assert_eq!(
            registry.register(first, control().0, submitter),
            Err(Admission::Duplicate)
        );
        assert_eq!(
            registry.register(third, control().0, submitter),
            Err(Admission::Busy)
        );
        assert_eq!(
            registry.finish(first, Some(Ok(()))),
            Some(Err(Error::Cancelled))
        );
        assert_eq!(registry.cancel(first, submitter), Cancellation::NotFound);
        assert_eq!(registry.register(third, control().0, submitter), Ok(()));
        assert_eq!(registry.finish(second, Some(Ok(42))), Some(Ok(42)));
        assert_eq!(registry.cancel(second, submitter), Cancellation::NotFound);
    }

    #[test]
    fn failure_blocks_registry() {
        for result in [None, Some(Err::<(), _>(Error::CancelUnconfirmed))] {
            let mut registry = Registry::default();
            let id = Uuid::from_u128(1);
            let submitter = owner(SUBMITTER);
            assert_eq!(registry.register(id, control().0, submitter), Ok(()));
            assert_eq!(registry.cancel(id, submitter), Cancellation::Accepted);
            let expected = result.as_ref().map(|_| Err(Error::CancelUnconfirmed));
            assert_eq!(registry.finish(id, result), expected);
            assert_eq!(
                registry.register(id, control().0, submitter),
                Err(Admission::Blocked)
            );
        }
    }

    /// 提交方可取消，非提交方被拒且不改变任务状态。
    #[test]
    fn cancel_binds_to_submitter() {
        let mut registry = Registry::default();
        let id = Uuid::from_u128(7);
        let submitter = owner(SUBMITTER);
        let other = owner(OTHER);
        assert_eq!(registry.cancel(id, submitter), Cancellation::NotFound);
        assert_eq!(registry.cancel(id, other), Cancellation::NotFound);
        assert_eq!(registry.register(id, control().0, submitter), Ok(()));
        assert_eq!(registry.cancel(id, other), Cancellation::Forbidden);
        assert!(registry.active(id));
        assert_eq!(registry.finish(id, Some(Ok(()))), Some(Ok(())));
        let id = Uuid::from_u128(8);
        assert_eq!(registry.register(id, control().0, submitter), Ok(()));
        assert_eq!(registry.cancel(id, submitter), Cancellation::Accepted);
        assert_eq!(
            registry.finish(id, Some(Ok(()))),
            Some(Err(Error::Cancelled))
        );
    }
}
