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
//! * a fresh result is always served;
//! * a request is only given code that was parsed with the options it asked
//!   for, so a safe include never runs scripts parsed for another one.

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

/// What a parsed file is valid for: the file's version (mtime and size) and
/// the `ParseOpts` it was parsed with.
pub struct Parsed {
    pub version: int,
    pub safe: bool,
    pub single: bool,
}

/// `Page::is_current`.
pub open spec fn is_current(p: Parsed, want: Parsed) -> bool {
    p.version == want.version && p.safe == want.safe && p.single == want.single
}

/// `load_page`: the cached page if it is current, otherwise the file parsed
/// again, which replaces it (and its cached output).
pub open spec fn load(cached: Option<Parsed>, want: Parsed) -> Parsed {
    match cached {
        Some(p) if is_current(p, want) => p,
        _ => want,
    }
}

pub proof fn code_matches_the_request(cached: Option<Parsed>, want: Parsed)
    ensures
        load(cached, want) == want,
{
}

/// Whatever was loaded before, a safe request gets safely parsed code.
pub proof fn safe_never_gets_scripts(cached: Option<Parsed>, before: Parsed, want: Parsed)
    requires
        want.safe,
    ensures
        load(Some(load(cached, before)), want).safe,
{
}

} // verus!

fn main() {}
