//! 引用状态迁移：把上一索引的一行与本轮证据合成候选索引的一行。纯函数，不访问存储。

use crate::provider::RefState;

/// 一个观测的可比较部分。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pointer {
    pub(crate) id: i64,
    pub(crate) digest: Vec<u8>,
    pub(crate) partial: bool,
    pub(crate) unknown: String,
    pub(crate) width: i32,
    pub(crate) contract: Option<Vec<u8>>,
}

/// 候选索引的一行。`ref_no` 为空表示需要分配新的本地引用号。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) ref_no: Option<i64>,
    pub(crate) identity: String,
    pub(crate) namespace: String,
    pub(crate) name: String,
    pub(crate) state: RefState,
    pub(crate) reason: Option<String>,
    pub(crate) observation: Option<i64>,
    pub(crate) review: Option<Vec<u8>>,
    pub(crate) missing: i32,
    pub(crate) missing_seq: Option<i64>,
    pub(crate) missing_generation: Option<i64>,
    pub(crate) tombstone: bool,
    pub(crate) replaced: bool,
    /// 原 `last_seen`；`touch` 为真时改用提交准备时的数据库时间。
    pub(crate) seen: Option<String>,
    pub(crate) touch: bool,
}

/// 上一索引中的一行及其指针观测。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Prior {
    pub(crate) entry: Entry,
    pub(crate) pointer: Option<Pointer>,
    /// 身份键使用稳定 ID。
    pub(crate) stable: bool,
    /// 上次成功全量之后出现过使缺席计数失效的隔离。
    pub(crate) reset: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Evidence {
    None,
    Seen {
        pointer: Pointer,
        conflict: bool,
        name: String,
    },
    NotFound,
    Denied,
    Unverified,
    Deleted,
    Malformed,
    Replaced,
}

/// 对象所在命名空间在本轮的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    Listed,
    Denied,
    Outside,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) full: bool,
    pub(crate) stable: bool,
    pub(crate) generation: i64,
    pub(crate) seq: i64,
    /// 同一代次上次成功全量的序号。
    pub(crate) last_full: Option<i64>,
}

/// 可见内容是否比旧观测少：出现新的未知部分，或部分可见且字段更少。
pub(crate) fn shrunk(new: &Pointer, old: &Pointer) -> bool {
    let parts = |text: &'_ str| -> Vec<String> {
        text.split(',')
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let known = parts(&old.unknown);
    parts(&new.unknown).iter().any(|part| !known.contains(part))
        || (new.partial && (!old.partial || new.width < old.width))
}

impl Entry {
    fn isolate(&mut self, state: RefState, reason: &str) {
        self.state = state;
        self.reason = Some(reason.to_owned());
        self.missing = 0;
        self.missing_seq = None;
        self.missing_generation = None;
    }

    /// 无指针的复核行：只记复核摘要，下一次成功全量同摘要才建立引用。
    fn review(identity: &str, namespace: &str, name: String, digest: Vec<u8>) -> Self {
        Self {
            ref_no: None,
            identity: identity.to_owned(),
            namespace: namespace.to_owned(),
            name,
            state: RefState::Review,
            reason: Some("recreated".to_owned()),
            observation: None,
            review: Some(digest),
            missing: 0,
            missing_seq: None,
            missing_generation: None,
            tombstone: false,
            replaced: false,
            seen: None,
            touch: true,
        }
    }

    /// 接受一次一致的观测。返回是否发生结构漂移。
    fn accept(&mut self, old: Option<&Pointer>, pointer: Pointer, name: String) -> bool {
        let accepted = match (&self.review, old) {
            (Some(digest), _) if *digest == pointer.digest => true,
            (_, Some(old)) => !shrunk(&pointer, old),
            (Some(_), None) => false,
            (None, None) => true,
        };
        self.name = name;
        self.touch = true;
        self.tombstone = false;
        if !accepted {
            let reason = if old.is_some() { "shrunk" } else { "recreated" };
            self.isolate(RefState::Review, reason);
            self.review = Some(pointer.digest);
            return false;
        }
        self.state = RefState::Active;
        self.reason = None;
        self.review = None;
        self.missing = 0;
        self.missing_seq = None;
        self.missing_generation = None;
        if old.is_some_and(|old| old.digest == pointer.digest) {
            return false;
        }
        let drift = old.is_some_and(|old| {
            old.contract.is_some() && pointer.contract.is_some() && old.contract != pointer.contract
        });
        self.observation = Some(pointer.id);
        drift
    }
}

/// 上一索引的一行在本轮的去向。第二项是需要另建的新引用，第三项是结构漂移。
pub(crate) fn carry(
    prior: Prior,
    evidence: Evidence,
    reach: Reach,
    frame: &Frame,
) -> (Entry, Option<Entry>, bool) {
    let Prior {
        entry: mut next,
        pointer,
        stable,
        reset,
    } = prior;
    let old = pointer.as_ref();
    if next.replaced {
        return (next, None, false);
    }
    if !frame.full {
        let drift = incremental(&mut next, old, evidence);
        return (next, None, drift);
    }
    if next.state == RefState::IdentityChanged {
        if let (
            Evidence::Seen {
                pointer,
                conflict: false,
                name,
            },
            Reach::Listed,
        ) = (evidence, reach)
        {
            let fresh = Entry::review(&next.identity, &next.namespace, name, pointer.digest);
            next.replaced = true;
            return (next, Some(fresh), false);
        }
        return (next, None, false);
    }
    if stable != frame.stable {
        next.isolate(RefState::IdentityChanged, "scheme");
        return (next, None, false);
    }
    let tomb =
        next.state == RefState::Deleted || (next.state == RefState::OutOfScope && next.tombstone);
    match reach {
        Reach::Outside => {
            next.tombstone = tomb;
            next.isolate(RefState::OutOfScope, "scope");
            return (next, None, false);
        }
        Reach::Denied => {
            if tomb {
                next.state = RefState::Deleted;
            } else {
                next.isolate(RefState::PermissionDenied, "subtree");
            }
            return (next, None, false);
        }
        Reach::Listed => {}
    }
    let mut drift = false;
    match evidence {
        Evidence::Seen {
            pointer,
            conflict: false,
            name,
        } => {
            if tomb && !frame.stable {
                let fresh = Entry::review(&next.identity, &next.namespace, name, pointer.digest);
                next.state = RefState::Deleted;
                next.tombstone = true;
                next.replaced = true;
                return (next, Some(fresh), false);
            }
            drift = next.accept(old, pointer, name);
        }
        Evidence::Seen { .. } if tomb && !frame.stable => next.state = RefState::Deleted,
        Evidence::Malformed if tomb && !frame.stable => next.state = RefState::Deleted,
        Evidence::Seen { .. } => {
            next.tombstone = false;
            next.isolate(RefState::Review, "conflict");
        }
        Evidence::Malformed => {
            next.tombstone = false;
            next.isolate(RefState::Review, "malformed");
        }
        Evidence::Replaced => next.isolate(RefState::IdentityChanged, "replaced"),
        Evidence::Denied => next.isolate(RefState::PermissionDenied, "object"),
        Evidence::Unverified | Evidence::Deleted => {
            next.isolate(RefState::Unverified, "detail_not_found");
        }
        Evidence::NotFound if tomb => next.state = RefState::Deleted,
        Evidence::NotFound => {
            let confirmed = next.state == RefState::Absent
                && next.missing == 1
                && !reset
                && next.missing_generation == Some(frame.generation)
                && next.missing_seq.is_some()
                && next.missing_seq == frame.last_full;
            if confirmed {
                next.state = RefState::Deleted;
                next.reason = Some("confirmed".to_owned());
                next.missing = 2;
                next.tombstone = true;
            } else {
                next.state = RefState::Absent;
                next.reason = Some("missing".to_owned());
                next.missing = 1;
            }
            next.missing_seq = Some(frame.seq);
            next.missing_generation = Some(frame.generation);
        }
        Evidence::None if tomb => next.state = RefState::Deleted,
        Evidence::None => {}
    }
    (next, None, drift)
}

/// 增量只更新有效引用；任何隔离都要等后续全量。
fn incremental(next: &mut Entry, old: Option<&Pointer>, evidence: Evidence) -> bool {
    if next.state != RefState::Active {
        return false;
    }
    match evidence {
        Evidence::Seen {
            pointer,
            conflict: false,
            name,
        } => return next.accept(old, pointer, name),
        Evidence::Seen { .. } => next.isolate(RefState::Review, "conflict"),
        Evidence::Malformed => next.isolate(RefState::Review, "malformed"),
        Evidence::Denied => next.isolate(RefState::PermissionDenied, "object"),
        Evidence::Unverified => next.isolate(RefState::Unverified, "detail_not_found"),
        Evidence::Deleted => next.isolate(RefState::Unverified, "deleted"),
        Evidence::None | Evidence::NotFound | Evidence::Replaced => {}
    }
    false
}

/// 没有当前引用的身份在本轮是否建立引用。
pub(crate) fn create(
    identity: &str,
    namespace: &str,
    staged: &str,
    evidence: Evidence,
    reach: Reach,
    full: bool,
) -> Option<Entry> {
    if reach != Reach::Listed {
        return None;
    }
    let (state, reason, observation, name) = match evidence {
        Evidence::Seen {
            pointer,
            conflict: false,
            name,
        } => (RefState::Active, None, Some(pointer.id), name),
        Evidence::Seen { name, .. } if full => (RefState::Review, Some("conflict"), None, name),
        Evidence::Malformed if full => {
            (RefState::Review, Some("malformed"), None, staged.to_owned())
        }
        _ => return None,
    };
    Some(Entry {
        ref_no: None,
        identity: identity.to_owned(),
        namespace: namespace.to_owned(),
        name,
        state,
        reason: reason.map(str::to_owned),
        observation,
        review: None,
        missing: 0,
        missing_seq: None,
        missing_generation: None,
        tombstone: false,
        replaced: false,
        seen: None,
        touch: true,
    })
}
