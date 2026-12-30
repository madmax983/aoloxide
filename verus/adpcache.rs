//! Verus model of the output cache of an ADP page
//! (`crates/nsd/src/adp/page.rs`, `AdpSource` in `nsd/adpeval.c`).
//!
//! `result` says whether a cached result exists, `locked` whether a thread
//! is replacing an expired one, `first` counts the threads building with no
//! result to replace, and `replacing` those replacing one.  We prove:
//!
//! * at most one thread replaces an expired result, and the page is locked
//!   exactly while it does, so a build that fails cannot leave it locked;
//! * a lookup never waits: it is served or it builds, and once a result
//!   exists there is always one to serve;
//! * a fresh result is always served.

use vstd::prelude::*;

verus! {

pub struct Page {
    pub result: bool,
    pub locked: bool,
    pub first: nat,
    pub replacing: nat,
}

pub enum Lookup {
    Hit,
    BuildFirst,
    Replace,
}

pub open spec fn inv(p: Page) -> bool {
    &&& p.replacing <= 1
    &&& p.locked <==> p.replacing == 1
    &&& p.locked ==> p.result
}

pub open spec fn new_page() -> Page {
    Page { result: false, locked: false, first: 0, replacing: 0 }
}

/// `Page::lookup`: what the caller does.
pub open spec fn outcome(p: Page, fresh: bool) -> Lookup {
    if !p.result {
        Lookup::BuildFirst
    } else if p.locked || fresh {
        Lookup::Hit
    } else {
        Lookup::Replace
    }
}

/// `Page::lookup`: the page afterwards.
pub open spec fn lookup(p: Page, fresh: bool) -> Page {
    match outcome(p, fresh) {
        Lookup::Hit => p,
        Lookup::BuildFirst => Page { first: p.first + 1, ..p },
        Lookup::Replace => Page { locked: true, replacing: p.replacing + 1, ..p },
    }
}

/// A build ends: `Build::finish` when `ok`, and then its `drop`, which
/// clears `locked` only if this build set it.
pub open spec fn end_first(p: Page, ok: bool) -> Page {
    Page { result: p.result || ok, first: (p.first - 1) as nat, ..p }
}

pub open spec fn end_replace(p: Page, ok: bool) -> Page {
    Page {
        result: p.result || ok,
        locked: false,
        replacing: (p.replacing - 1) as nat,
        ..p
    }
}

pub proof fn new_holds()
    ensures
        inv(new_page()),
{
}

pub proof fn lookup_preserves(p: Page, fresh: bool)
    requires
        inv(p),
    ensures
        inv(lookup(p, fresh)),
{
}

pub proof fn end_preserves(p: Page, ok: bool)
    requires
        inv(p),
    ensures
        p.first > 0 ==> inv(end_first(p, ok)),
        p.replacing > 0 ==> inv(end_replace(p, ok)),
{
}

/// A result never disappears, so once there is one nobody builds a first.
pub proof fn result_stays(p: Page, fresh: bool, ok: bool)
    requires
        p.result,
    ensures
        lookup(p, fresh).result,
        end_first(p, ok).result,
        end_replace(p, ok).result,
        outcome(p, fresh) != Lookup::BuildFirst,
{
}

/// While one thread replaces the result, every other lookup is served.
pub proof fn served_while_replacing(p: Page, fresh: bool, again: bool)
    requires
        inv(p),
        outcome(p, fresh) == Lookup::Replace,
    ensures
        outcome(lookup(p, fresh), again) == Lookup::Hit,
{
}

pub proof fn fresh_is_served(p: Page)
    requires
        p.result,
    ensures
        outcome(p, true) == Lookup::Hit,
{
}

/// A replacement that fails leaves the page ready for the next one.
pub proof fn failure_can_be_retried(p: Page)
    requires
        inv(p),
        outcome(p, false) == Lookup::Replace,
    ensures
        outcome(end_replace(lookup(p, false), false), false) == Lookup::Replace,
{
}

} // verus!

fn main() {}
