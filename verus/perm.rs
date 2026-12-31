//! Verus model of how `nsperm` combines the rule of the request's method
//! with the `GET` rule (`Perms::authorize` in `crates/nsperm/src/lib.rs`).
//!
//! A rule found for a request is the path it was registered for and whether
//! it admits the caller.  We prove:
//!
//! * a page whose `GET` rule refuses the caller is open to another method
//!   only if that method has its own rule, at the `GET` rule's path or
//!   beneath it, that admits the caller;
//! * no request is admitted that AOLserver's per-method lookup refuses;
//! * `GET` itself is decided by its own rule alone.

use vstd::prelude::*;

verus! {

pub struct Rule {
    pub path: Seq<int>,
    pub admits: bool,
}

/// `Perm::is_within`: `path` is `base` or beneath it.
pub open spec fn within(path: Seq<int>, base: Seq<int>) -> bool {
    &&& base.len() <= path.len()
    &&& forall|i: int| 0 <= i < base.len() ==> path[i] == base[i]
}

/// AOLserver's `AuthProc`: only the method's own rule counts.
pub open spec fn aolserver(own: Option<Rule>) -> bool {
    match own {
        Some(r) => r.admits,
        None => true,
    }
}

/// The method's own rule replaces the `GET` rule.
pub open spec fn replaces(own: Option<Rule>, get: Rule) -> bool {
    match own {
        Some(r) => within(r.path, get.path),
        None => false,
    }
}

/// `Perms::authorize`.
pub open spec fn authorize(own: Option<Rule>, get: Option<Rule>) -> bool {
    &&& aolserver(own)
    &&& match get {
        Some(g) => replaces(own, g) || g.admits,
        None => true,
    }
}

pub proof fn get_rule_covers_other_methods(own: Option<Rule>, get: Rule)
    requires
        !get.admits,
        authorize(own, Some(get)),
    ensures
        own is Some,
        own->Some_0.admits,
        within(own->Some_0.path, get.path),
{
}

pub proof fn never_looser_than_aolserver(own: Option<Rule>, get: Option<Rule>)
    requires
        authorize(own, get),
    ensures
        aolserver(own),
{
}

pub proof fn get_is_decided_by_its_own_rule(get: Option<Rule>)
    ensures
        authorize(get, get) == aolserver(get),
{
    if let Some(g) = get {
        assert(within(g.path, g.path));
    }
}

} // verus!

fn main() {}
