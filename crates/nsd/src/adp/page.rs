//! Shared pages and their cached output (`Page` and `AdpCache` in
//! `nsd/adpeval.c`).
//!
//! `ns_adp_include -cache ttl` runs a page once, keeps its output with the
//! parsed page, and replays it until the ttl has passed.  A `-nocache`
//! include made while the output is being built is not run: it leaves a mark
//! in the output, which becomes a script block of the cached code and so
//! runs on every request.
//!
//! No thread ever waits for another one's build, so pages that cache each
//! other cannot deadlock.  `verus/adpcache.rs` proves the state machine.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::parse::{AdpCode, Block, ParseOpts};

/// A parsed file, shared by every interp of a server.
#[derive(Debug)]
pub struct Page {
    /// Modification time of the file when it was read.
    pub mtime: i64,
    /// Size of the file when it was read.
    pub size: u64,
    /// The options `code` was parsed with.
    pub opts: ParseOpts,
    /// The parsed file.
    pub code: AdpCode,
    cache: Mutex<PageCache>,
}

#[derive(Debug, Default)]
struct PageCache {
    result: Option<CachedResult>,
    /// One thread is replacing an expired result.
    locked: bool,
}

#[derive(Debug)]
struct CachedResult {
    code: Arc<AdpCode>,
    /// `None`: too far ahead to represent, so never.
    expires: Option<Instant>,
}

/// What to do for a cached include of a page.
#[derive(Debug)]
pub enum Lookup<'a> {
    /// Replay this output.
    Hit(Arc<AdpCode>),
    /// Run the page and give its output to [`Build::finish`].
    Build(Build<'a>),
}

/// Permission to build a page's cached output.  Dropping it without a
/// result, as when the page fails, lets the next request try again.
#[derive(Debug)]
pub struct Build<'a> {
    page: &'a Page,
    /// This build holds `locked`.  The first one does not: threads that
    /// find no result at all each build their own.
    locked: bool,
}

impl Page {
    /// Whether this is the file as it is now, parsed with `opts`.
    pub fn is_current(&self, mtime: i64, size: u64, opts: ParseOpts) -> bool {
        self.mtime == mtime && self.size == size && self.opts == opts
    }

    /// A page with no cached output.
    pub fn new(mtime: i64, size: u64, opts: ParseOpts, code: AdpCode) -> Self {
        Self {
            mtime,
            size,
            opts,
            code,
            cache: Mutex::default(),
        }
    }

    fn cache(&self) -> MutexGuard<'_, PageCache> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The cached output if it is fresh, or stale but already being
    /// replaced by another thread; otherwise a [`Build`].
    pub fn lookup(&self, now: Instant) -> Lookup<'_> {
        let mut c = self.cache();
        let locked = match &c.result {
            Some(r) if c.locked || r.expires.is_none_or(|t| t >= now) => {
                return Lookup::Hit(Arc::clone(&r.code));
            }
            Some(_) => {
                c.locked = true;
                true
            }
            None => false,
        };
        drop(c);
        Lookup::Build(Build { page: self, locked })
    }
}

impl Build<'_> {
    /// Cache `code` until `ttl` after `now`.
    pub fn finish(self, code: Arc<AdpCode>, now: Instant, ttl: Duration) {
        self.page.cache().result = Some(CachedResult {
            code,
            expires: now.checked_add(ttl),
        });
    }
}

impl Drop for Build<'_> {
    fn drop(&mut self) {
        if self.locked {
            self.page.cache().locked = false;
        }
    }
}

/// The `-nocache` includes met while the output of a page is being built.
#[derive(Debug)]
pub struct Embeds {
    mark: String,
    scripts: Vec<String>,
}

impl Embeds {
    /// `id` should be random, so that a page's own text does not contain
    /// the mark.
    pub fn new(id: u64) -> Self {
        Self {
            mark: format!("\u{1}adp-{id:016x}\u{1}"),
            scripts: Vec::new(),
        }
    }

    /// Remember `script`; returns the mark to put in the output.
    pub fn add(&mut self, script: String) -> String {
        self.scripts.push(script);
        format!("{}{}\u{1}", self.mark, self.scripts.len() - 1)
    }

    /// Turn captured output into code: text, and a script block at each
    /// mark.  The text is never parsed, so a `<%` in it is only text.
    pub fn compile(&self, output: &str) -> AdpCode {
        let mut blocks = Vec::new();
        let mut line = 0;
        for (i, part) in output.split(self.mark.as_str()).enumerate() {
            let embed = if i == 0 { None } else { self.embed(part) };
            let text = embed.map_or(part, |(script, rest)| {
                blocks.push((Block::Script(script.to_owned()), line));
                rest
            });
            if !text.is_empty() {
                blocks.push((Block::Text(text.to_owned()), line));
                line += text.matches('\n').count();
            }
        }
        AdpCode { blocks }
    }

    /// The script a mark stands for, and the text after it.
    fn embed<'a>(&'a self, after_mark: &'a str) -> Option<(&'a str, &'a str)> {
        let (n, rest) = after_mark.split_once('\u{1}')?;
        let script = self.scripts.get(n.parse::<usize>().ok()?)?;
        Some((script, rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TTL: Duration = Duration::from_secs(10);

    fn text(s: &str) -> Arc<AdpCode> {
        Arc::new(Embeds::new(0).compile(s))
    }

    fn build(l: Lookup<'_>) -> Build<'_> {
        match l {
            Lookup::Build(b) => b,
            Lookup::Hit(c) => panic!("unexpected hit: {c:?}"),
        }
    }

    fn hit(l: &Lookup<'_>) -> Arc<AdpCode> {
        match l {
            Lookup::Hit(c) => Arc::clone(c),
            Lookup::Build(_) => panic!("unexpected build"),
        }
    }

    #[test]
    fn a_result_is_used_until_it_expires() {
        let p = Page::new(0, 0, ParseOpts::default(), AdpCode::default());
        let t = Instant::now();
        build(p.lookup(t)).finish(text("one"), t, TTL);
        assert_eq!(hit(&p.lookup(t + TTL)), text("one"));
        let later = t + TTL + Duration::from_millis(1);
        build(p.lookup(later)).finish(text("two"), later, TTL);
        assert_eq!(hit(&p.lookup(later)), text("two"));
    }

    #[test]
    fn an_expired_result_is_served_while_one_thread_replaces_it() {
        let p = Page::new(0, 0, ParseOpts::default(), AdpCode::default());
        let t = Instant::now();
        build(p.lookup(t)).finish(text("old"), t, TTL);
        let later = t + TTL * 2;
        let b = build(p.lookup(later));
        assert_eq!(hit(&p.lookup(later)), text("old"));
        b.finish(text("new"), later, TTL);
        assert_eq!(hit(&p.lookup(later)), text("new"));
    }

    #[test]
    fn an_abandoned_build_leaves_the_page_buildable() {
        let p = Page::new(0, 0, ParseOpts::default(), AdpCode::default());
        let t = Instant::now();
        drop(build(p.lookup(t)));
        build(p.lookup(t)).finish(text("old"), t, TTL);
        let later = t + TTL * 2;
        drop(build(p.lookup(later)));
        drop(build(p.lookup(later)));
    }

    #[test]
    fn first_builds_do_not_wait_for_each_other() {
        let p = Page::new(0, 0, ParseOpts::default(), AdpCode::default());
        let t = Instant::now();
        let (a, b) = (build(p.lookup(t)), build(p.lookup(t)));
        a.finish(text("a"), t, TTL);
        assert_eq!(hit(&p.lookup(t)), text("a"));
        b.finish(text("b"), t, TTL);
        assert_eq!(hit(&p.lookup(t)), text("b"));
    }

    #[test]
    fn a_ttl_beyond_the_clock_never_expires() {
        let p = Page::new(0, 0, ParseOpts::default(), AdpCode::default());
        let t = Instant::now();
        build(p.lookup(t)).finish(text("x"), t, Duration::MAX);
        hit(&p.lookup(t + TTL));
    }

    #[test]
    fn marks_become_scripts_and_text_stays_text() {
        let mut e = Embeds::new(7);
        let (a, b) = (e.add("one".into()), e.add("two".into()));
        let mark = e.mark.clone();
        let code = e.compile(&format!("x\n<% exit %>{a}{b}y\n{a}{mark}9\u{1}{mark}"));
        let t = |s: &str| Block::Text(s.into());
        let s = |s: &str| Block::Script(s.into());
        assert_eq!(
            code.blocks,
            vec![
                (t("x\n<% exit %>"), 0),
                (s("one"), 1),
                (s("two"), 1),
                (t("y\n"), 1),
                (s("one"), 2),
                (t("9\u{1}"), 2),
            ]
        );
        assert_eq!(e.compile(""), AdpCode::default());
    }
}
