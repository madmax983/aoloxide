//! `ns_adp_ctl safe|singlescript`, the `safeeval` and `singlescript`
//! parameters, `ns_adp_safeeval` and `ns_adp_parse -safe`.

#![allow(clippy::unwrap_used)]

mod common;

use common::TestServer;

/// Its script runs only when the page is not safe.
const MIXED: &str = "a<% ns_adp_puts -nonewline X %>b<script runat=server>ns_adp_puts -nonewline Y</script>c<%= Z %>d";
/// Valid only as a single script.
const SPLIT: &str = "<% foreach x {1 2} { %>[$x {\\\n<%= $x %><% } %>.";

fn start(params: &str, pages: &[(&str, &str)]) -> TestServer {
    TestServer::start(params, |home| {
        let dir = home.join("servers/s1/pages");
        std::fs::write(dir.join("mixed.adp"), MIXED).unwrap();
        std::fs::write(dir.join("split.adp"), SPLIT).unwrap();
        for (name, text) in pages {
            std::fs::write(dir.join(name), text).unwrap();
        }
    })
}

const SPLIT_OUT: &str = "[$x {\\\n1[$x {\\\n2.";

#[test]
fn ctl_safe_drops_the_scripts_of_included_pages() {
    let srv = start(
        "",
        &[(
            "p.adp",
            "<%= [ns_adp_ctl safe] %><%= [ns_adp_ctl safe 1][ns_adp_ctl safe] %>\
             <% ns_adp_include mixed.adp %><% ns_adp_ctl safe 0; ns_adp_include mixed.adp %>",
        )],
    );
    // Parsed unsafe first, so a safe include must not use that copy.
    assert_eq!(srv.get("/mixed.adp").body, "aXbYcZd");
    assert_eq!(srv.get("/p.adp").body, "001abcdaXbYcZd");
    // The option ends with the page.
    assert_eq!(srv.get("/p.adp").body, "001abcdaXbYcZd");
    assert_eq!(srv.get("/mixed.adp").body, "aXbYcZd");
}

#[test]
fn ctl_singlescript_joins_the_blocks_of_included_pages() {
    let srv = start(
        "",
        &[(
            "p.adp",
            "<%= [ns_adp_ctl singlescript 1][ns_adp_ctl singlescript] %><% ns_adp_include split.adp %>",
        )],
    );
    assert_ne!(srv.get("/split.adp").body, SPLIT_OUT);
    assert_eq!(srv.get("/p.adp").body, format!("01{SPLIT_OUT}"));
    assert_ne!(srv.get("/split.adp").body, SPLIT_OUT);
}

#[test]
fn cached_output_is_not_shared_between_safe_and_unsafe() {
    let srv = start(
        "",
        &[
            ("u.adp", "<% ns_adp_include -cache 60 mixed.adp %>"),
            (
                "s.adp",
                "<% ns_adp_ctl safe 1; ns_adp_include -cache 60 mixed.adp %>",
            ),
        ],
    );
    for _ in 0..2 {
        assert_eq!(srv.get("/u.adp").body, "aXbYcZd");
        assert_eq!(srv.get("/s.adp").body, "abcd");
    }
}

/// Strings are parsed with the options of the command alone, as in C, so
/// these do not depend on `ns_adp_ctl`.
#[test]
fn strings_are_safe_only_when_asked() {
    let srv = start(
        "",
        &[
            (
                "safe.adp",
                "<% set t {a<% ns_adp_puts X %>b}
                   ns_adp_puts [ns_adp_safeeval $t]|[ns_adp_parse -safe $t]|[ns_adp_parse -string -safe $t]
                   ns_adp_puts [ns_adp_parse -safe -file mixed.adp]|[ns_adp_parse -file mixed.adp]
                   ns_adp_puts [ns_adp_safeeval -file mixed.adp] %>",
            ),
            (
                "ctl.adp",
                "<% set t {a<%= X %>b}
                   ns_adp_ctl safe 1; ns_adp_ctl singlescript 1
                   ns_adp_puts [ns_adp_eval $t]|[ns_adp_parse $t]|[ns_adp_parse -file mixed.adp] %>",
            ),
        ],
    );
    assert_eq!(srv.get("/safe.adp").body, "ab|ab|ab\nabcd|aXbYcZd\n-file\n");
    assert_eq!(srv.get("/ctl.adp").body, "aXb|aXb|aXbYcZd\n");
}

#[test]
fn safeeval_parameter_keeps_registered_tags() {
    let srv = start("ns_param safeeval true", &[("t.adp", "<% X %><up>-")]);
    assert_eq!(srv.get("/mixed.adp").body, "abcd");
    // A tag is the server's own code: it runs, scripts in its text included.
    let s1 = srv.nsd.server("s1").unwrap();
    nsd::interp::with_interp(s1, |i| i.eval("ns_adp_registertag up {<%= tag %>}"))
        .unwrap()
        .unwrap();
    assert_eq!(srv.get("/t.adp").body, "tag-");
}

#[test]
fn singlescript_parameter() {
    // Tcl would join the lines of a braced word.
    let text = "f \\\n  g";
    let srv = start("ns_param singlescript true", &[("t.adp", text)]);
    assert_eq!(srv.get("/t.adp").body, text);
    assert_eq!(srv.get("/split.adp").body, SPLIT_OUT);
    assert_eq!(srv.get("/mixed.adp").body, "aXbYcZd");
}
