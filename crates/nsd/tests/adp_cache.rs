//! `ns_adp_include -cache` and the ttl of an ADP `map`.

#![allow(clippy::unwrap_used)]

mod common;

use common::TestServer;
use std::path::Path;
use std::time::Duration;

/// Counts its runs in `nsv n $name` and shows its argument.
const COUNTER: &str = "<%= [nsv_incr n [file tail [ns_adp_argv 0]]]:[ns_adp_argv 1] %>";

fn write(home: &Path, name: &str, text: &str) {
    let path = home.join("servers/s1/pages").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn start(params: &str, pages: &[(&str, &str)]) -> TestServer {
    TestServer::start(params, |home| {
        write(home, "count.adp", COUNTER);
        for (name, text) in pages {
            write(home, name, text);
        }
    })
}

#[test]
fn output_is_replayed_until_the_ttl_passes() {
    let srv = start(
        "",
        &[
            (
                "p.adp",
                "[<% ns_adp_include -cache 60 count.adp [ns_queryget a] %>]",
            ),
            (
                "short.adp",
                "<% ns_adp_include -cache 0:200000 brief.adp %>",
            ),
            ("brief.adp", COUNTER),
            ("plain.adp", "<% ns_adp_include count.adp x %>"),
        ],
    );
    assert_eq!(srv.get("/p.adp?a=one").body, "[1:one]");
    // The arguments are not part of the key.
    assert_eq!(srv.get("/p.adp?a=two").body, "[1:one]");
    // Without -cache the page runs, and the cached output stays.
    assert_eq!(srv.get("/plain.adp").body, "2:x");
    assert_eq!(srv.get("/p.adp").body, "[1:one]");

    assert_eq!(srv.get("/short.adp").body, "1:");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(srv.get("/short.adp").body, "2:");
}

#[test]
fn editing_the_file_drops_its_output() {
    let srv = start("", &[("p.adp", "<% ns_adp_include -cache 60 count.adp %>")]);
    assert_eq!(srv.get("/p.adp").body, "1:");
    write(&srv.nsd.global.info.home, "count.adp", "edited");
    assert_eq!(srv.get("/p.adp").body, "edited");
}

#[test]
fn nocache_includes_run_every_time() {
    let srv = start(
        "",
        &[
            ("p.adp", "<% ns_adp_include -cache 60 outer.adp a %>"),
            (
                "outer.adp",
                "<%= [nsv_incr n outer] %>(<% ns_adp_include -nocache count.adp {x; $y} %>)\
                 <% ns_adp_include sub/in.adp %>.",
            ),
            // Relative to its own directory, not to that of outer.adp.
            ("sub/in.adp", "<% ns_adp_include -nocache deep.adp %>"),
            ("sub/deep.adp", COUNTER),
            // With nothing being cached, -nocache is a plain include.
            ("plain.adp", "<% ns_adp_include -nocache count.adp z %>"),
        ],
    );
    assert_eq!(srv.get("/p.adp").body, "1(1:x; $y)1:.");
    assert_eq!(srv.get("/p.adp").body, "1(2:x; $y)2:.");
    assert_eq!(srv.get("/plain.adp").body, "3:z");
}

#[test]
fn nested_caches_keep_their_own_time() {
    let srv = start(
        "",
        &[
            ("p.adp", "<% ns_adp_include -cache 60 a.adp %>"),
            (
                "a.adp",
                "a<%= [nsv_incr n a] %><% ns_adp_include -cache 60 b.adp %>",
            ),
            (
                "b.adp",
                "b<%= [nsv_incr n b] %><% ns_adp_include -nocache count.adp %>",
            ),
            ("q.adp", "<% ns_adp_include -cache 60 b.adp %>"),
        ],
    );
    // -nocache escapes the cache of the page that has it, not those around it.
    assert_eq!(srv.get("/p.adp").body, "a1b11:");
    assert_eq!(srv.get("/p.adp").body, "a1b11:");
    assert_eq!(srv.get("/q.adp").body, "b12:");
    assert_eq!(srv.get("/q.adp").body, "b13:");
}

#[test]
fn cached_output_is_not_run_as_code() {
    let srv = start(
        "",
        &[
            (
                "p.adp",
                "<% ns_adp_include -cache 60 echo.adp [ns_queryget a] %>",
            ),
            ("echo.adp", "<%= [ns_adp_argv 1] %>"),
        ],
    );
    let want = "<% nsv_set n hacked 1 %>";
    for _ in 0..2 {
        assert_eq!(
            srv.get("/p.adp?a=%3C%25+nsv_set+n+hacked+1+%25%3E").body,
            want
        );
    }
}

#[test]
fn ctl_nocache_turns_the_cache_off_for_the_page() {
    let srv = start(
        "",
        &[
            ("p.adp", "<% ns_adp_include -cache 60 count.adp %>"),
            (
                "off.adp",
                "<%= [ns_adp_ctl nocache 1][ns_adp_ctl nocache] %>/<% ns_adp_include -cache 60 count.adp %>",
            ),
        ],
    );
    assert_eq!(srv.get("/p.adp").body, "1:");
    assert_eq!(srv.get("/off.adp").body, "01/2:");
    assert_eq!(srv.get("/p.adp").body, "1:");
}

#[test]
fn a_page_that_stops_itself_is_not_cached() {
    let srv = start(
        "",
        &[
            ("brk.adp", "[<% ns_adp_include -cache 60 b.adp %>]"),
            ("b.adp", "<%= [nsv_incr n b] %><% ns_adp_break %>never"),
            ("abt.adp", "[<% ns_adp_include -cache 60 a.adp %>]"),
            ("a.adp", "gone<% ns_adp_abort %>"),
            ("ret.adp", "[<% ns_adp_include -cache 60 r.adp %>]"),
            ("r.adp", "<%= [nsv_incr n r] %><% ns_adp_return %>never"),
        ],
    );
    assert_eq!(srv.get("/brk.adp").body, "[1");
    assert_eq!(srv.get("/brk.adp").body, "[2");
    assert!(!srv.get("/abt.adp").body.contains("gone"));
    // ns_adp_return only ends the file, so that output is complete.
    assert_eq!(srv.get("/ret.adp").body, "[1]");
    assert_eq!(srv.get("/ret.adp").body, "[1]");
}

#[test]
fn a_failed_build_is_tried_again() {
    let srv = start(
        "ns_param stricterror true",
        &[
            ("p.adp", "<% ns_adp_include -cache 0:1 f.adp %>"),
            (
                "f.adp",
                "<% if {[nsv_incr n f] in {1 3}} {error boom} %>ok<%= [nsv_get n f] %>",
            ),
        ],
    );
    // Run 1 has nothing to replace, and run 3 replaces an expired result.
    for want in ["", "ok2", "", "ok4"] {
        assert_eq!(srv.get("/p.adp").body, want);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn others_get_the_expired_output_while_it_is_rebuilt() {
    let srv = start(
        "",
        &[
            ("p.adp", "<% ns_adp_include -cache 0:1 slow.adp %>"),
            (
                "slow.adp",
                "<% set run [nsv_incr n slow]
                    for {set i 0} {$run == 2 && ![nsv_exists n go] && $i < 1000} {incr i} {after 10}
                 %><%= $run %>",
            ),
            ("run.adp", "<%= [nsv_get n slow] %>"),
            ("go.adp", "<% nsv_set n go 1 %>"),
        ],
    );
    assert_eq!(srv.get("/p.adp").body, "1");
    std::thread::sleep(Duration::from_millis(5));
    std::thread::scope(|s| {
        let rebuild = s.spawn(|| srv.get("/p.adp").body);
        while srv.get("/run.adp").body != "2" {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(srv.get("/p.adp").body, "1");
        srv.get("/go.adp");
        assert_eq!(rebuild.join().unwrap(), "2");
    });
}

#[test]
fn map_with_a_ttl_caches_whole_pages() {
    let srv = start(
        "ns_param map \"/c/*.adp 60\"\nns_param map \"GET /x y z\"",
        &[
            (
                "c/p.adp",
                "<%= [nsv_incr n p] %><% ns_adp_include -nocache ../count.adp %>",
            ),
            ("u.adp", "<%= [nsv_incr n u] %>"),
        ],
    );
    assert_eq!(srv.get("/c/p.adp").body, "11:");
    assert_eq!(srv.get("/c/p.adp").body, "12:");
    assert_eq!(srv.get("/u.adp").body, "1");
    assert_eq!(srv.get("/u.adp").body, "2");
    assert!(srv
        .log()
        .iter()
        .any(|l| l.contains("adp[s1]: invalid map: GET /x y z")));
}

#[test]
fn arguments_are_checked() {
    let srv = start(
        "",
        &[(
            "p.adp",
            "<% foreach a {{} -nocache {-cache 5} {-cache x count.adp} {-cache -1 count.adp} \
             {-cache -0 count.adp}} {
                catch {ns_adp_include {*}$a} m
                ns_adp_puts $m
             } %>",
        )],
    );
    let body = srv.get("/p.adp").body;
    let lines: Vec<&str> = body.lines().collect();
    let usage = "should be \"ns_adp_include ?-cache ttl | -nocache? file ?args ...?\"";
    assert!(lines[..3].iter().all(|l| l.contains(usage)), "{body}");
    assert!(lines[3].contains("\"x\""), "{body}");
    assert_eq!(lines[4], "invalid ttl: -1");
    assert_eq!(lines[5], "1:");
}
