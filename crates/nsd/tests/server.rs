//! End-to-end tests: boot a real server and talk HTTP to it.

#![allow(clippy::unwrap_used)]

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use common::{Response, TestServer};

#[test]
fn serves_static_files_and_index() {
    let srv = TestServer::start("", |home| {
        let p = home.join("servers/s1/pages");
        std::fs::write(p.join("hello.txt"), "hello world").unwrap();
        std::fs::create_dir_all(p.join("dir")).unwrap();
        std::fs::write(p.join("dir/index.html"), "<p>index</p>").unwrap();
    });
    let r = srv.get("/hello.txt");
    assert_eq!(r.status, 200, "{r:?}");
    assert_eq!(r.body, "hello world");
    assert_eq!(r.header("content-type"), Some("text/plain"));
    assert_eq!(r.header("content-length"), Some("11"));
    assert!(r.header("server").unwrap().starts_with("AOLserver/4.5"));
    assert!(r.header("last-modified").is_some());

    let r = srv.get("/dir");
    assert_eq!(r.status, 302);
    assert!(r.header("location").unwrap().ends_with("/dir/"));
    let r = srv.get("/dir/");
    assert_eq!(r.status, 200);
    assert_eq!(r.body, "<p>index</p>");

    let r = srv.get("/missing.html");
    assert_eq!(r.status, 404);
    assert!(r.body.contains("Not Found"));
    assert!(
        r.body.len() >= 514,
        "error pages are padded to errorminsize"
    );

    let r = srv.get("/../../../etc/passwd");
    assert_eq!(r.status, 404, "no escaping the page root");
}

#[test]
fn conditional_get_and_head() {
    let srv = TestServer::start("", |home| {
        std::fs::write(home.join("servers/s1/pages/a.html"), "<b>a</b>").unwrap();
    });
    let r = srv.get("/a.html");
    let lm = r.header("last-modified").unwrap().to_owned();
    let raw = srv.raw(&format!(
        "GET /a.html HTTP/1.0\r\nIf-Modified-Since: {lm}\r\n\r\n"
    ));
    assert_eq!(Response::parse(&raw).status, 304);
    let raw = srv.raw("HEAD /a.html HTTP/1.0\r\n\r\n");
    let r = Response::parse(&raw);
    assert_eq!(r.status, 200);
    assert_eq!(r.header("content-length"), Some("8"));
    assert_eq!(r.body, "");
}

#[test]
fn tcl_request_procs_and_filters() {
    let srv = TestServer::start("", |home| {
        let lib = home.join("servers/s1/modules/tcl");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::write(
            lib.join("app.tcl"),
            r#"
ns_register_proc GET /hello hello_proc
proc hello_proc {} {
    set name [ns_queryget name world]
    ns_return 200 text/plain "hello $name from [ns_conn url] via [ns_conn method]"
}
ns_register_proc POST /echo echo_proc
proc echo_proc {} {
    set form [ns_conn form]
    ns_return 201 text/plain "[ns_set get $form a]+[ns_set get $form b]"
}
ns_register_filter preauth GET /secret/* deny_filter
proc deny_filter {why} {
    ns_returnforbidden
    return filter_return
}
ns_register_proc GET /error error_proc
proc error_proc {} { error "boom" }
ns_register_proc GET /nsv nsv_proc
proc nsv_proc {} {
    nsv_incr counter hits
    ns_return 200 text/plain [nsv_get counter hits]
}
ns_register_proc GET /headers headers_proc
proc headers_proc {} {
    set h [ns_conn headers]
    ns_set put [ns_conn outputheaders] X-Echo [ns_set iget $h x-test]
    ns_return 200 text/plain [ns_set size $h]
}
ns_register_proc GET /redirect redirect_proc
proc redirect_proc {} { ns_returnredirect /hello }
ns_register_proc GET /internal internal_proc
proc internal_proc {} { ns_internalredirect /hello }
"#,
        )
        .unwrap();
    });
    let r = srv.get("/hello?name=Mark");
    assert_eq!(r.status, 200, "{r:?} {:?}", srv.log());
    // Applying the saved init script to a fresh conn interp must be clean.
    let errors: Vec<String> = srv
        .log()
        .into_iter()
        .filter(|l| l.contains("Error:"))
        .collect();
    assert_eq!(errors.len(), 0, "{errors:?}");
    assert_eq!(r.body, "hello Mark from /hello via GET");

    let body = "a=1&b=two+words";
    let raw = srv.raw(&format!(
        "POST /echo HTTP/1.0\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    ));
    let r = Response::parse(&raw);
    assert_eq!(r.status, 201);
    assert_eq!(r.body, "1+two words");

    assert_eq!(srv.get("/secret/x").status, 403);
    let r = srv.get("/error");
    assert_eq!(r.status, 500);
    assert!(srv.log().iter().any(|l| l.contains("boom")));

    assert_eq!(srv.get("/nsv").body, "1");
    assert_eq!(srv.get("/nsv").body, "2");

    let raw = srv.raw("GET /headers HTTP/1.0\r\nX-Test: yes\r\nHost: h\r\n\r\n");
    let r = Response::parse(&raw);
    assert_eq!(r.header("x-echo"), Some("yes"));
    assert_eq!(r.body, "2");

    let r = srv.get("/redirect");
    assert_eq!(r.status, 302);
    assert!(r.header("location").unwrap().ends_with("/hello"));
    let r = srv.get("/internal");
    assert_eq!(r.status, 200);
    assert!(r.body.starts_with("hello world"));
}

#[test]
fn adp_pages() {
    let srv = TestServer::start("", |home| {
        let p = home.join("servers/s1/pages");
        std::fs::write(
            p.join("index.adp"),
            "<html><% set x 6 %><%= [expr {$x * 7}] %> <% ns_adp_include inc.adp a b %>|<script runat=server>ns_adp_puts -nonewline [ns_adp_argc]</script></html>",
        )
        .unwrap();
        std::fs::write(
            p.join("inc.adp"),
            "inc:<%= [ns_adp_argv 1][ns_adp_argv 2] %>",
        )
        .unwrap();
        std::fs::write(p.join("break.adp"), "before<% ns_adp_break %>after").unwrap();
        std::fs::write(p.join("err.adp"), "x<% error oops %>y").unwrap();
    });
    let r = srv.get("/index.adp");
    assert_eq!(r.status, 200, "{r:?} {:?}", srv.log());
    assert_eq!(r.body, "<html>42 inc:ab|1</html>");
    assert!(r.header("content-type").unwrap().starts_with("text/html"));
    let r = srv.get("/");
    assert_eq!(r.body, "<html>42 inc:ab|1</html>");
    assert_eq!(srv.get("/break.adp").body, "before");
    assert_eq!(srv.get("/err.adp").body, "xy");
}

/// Write pages into the test server's page root.
fn write_pages(home: &std::path::Path, pages: &[(&str, &str)]) {
    for (name, text) in pages {
        std::fs::write(home.join("servers/s1/pages").join(name), text).unwrap();
    }
}

#[test]
fn adp_errorpage() {
    let srv = TestServer::start("ns_param errorpage oops.adp", |home| {
        write_pages(
            home,
            &[
                (
                    "oops.adp",
                    "[sorry: <%= [lindex [split [ns_adp_argv 1] \n] 0] %>]",
                ),
                ("err.adp", "x<% error one %>y<% error two %>z"),
                ("outer.adp", "a<% ns_adp_include err.adp %>b"),
                ("ok.adp", "fine"),
            ],
        );
    });
    assert_eq!(srv.get("/ok.adp").body, "fine");
    assert_eq!(srv.get("/err.adp").body, "x[sorry: one]y[sorry: two]z");
    assert_eq!(srv.get("/outer.adp").body, "ax[sorry: one]y[sorry: two]zb");
}

#[test]
fn adp_errorpage_that_fails_does_not_recurse() {
    let srv = TestServer::start("ns_param errorpage bad.adp", |home| {
        write_pages(
            home,
            &[
                ("bad.adp", "(<% error inner %>)"),
                ("err.adp", "x<% error outer %>y"),
            ],
        );
    });
    assert_eq!(srv.get("/err.adp").body, "x()y");
    let n = |what: &str| srv.log().iter().filter(|l| l.contains(what)).count();
    assert_eq!(
        (n("Error: outer"), n("Error: inner")),
        (1, 1),
        "{:?}",
        srv.log()
    );
}

#[test]
fn adp_errorpage_may_close_the_connection() {
    // Closing resets the ADP state, but the page is still the error page.
    let srv = TestServer::start("ns_param errorpage close.adp", |home| {
        write_pages(
            home,
            &[
                ("close.adp", "sorry<% ns_adp_close %><% error inner %>"),
                ("err.adp", "x<% error outer %>"),
                ("ok.adp", "fine"),
            ],
        );
    });
    assert_eq!(srv.get("/err.adp").body, "xsorry");
    // The page is still running when the client sees the connection close.
    let n = || {
        let log = srv.log();
        log.iter().filter(|l| l.contains("Error: inner")).count()
    };
    for _ in 0..500 {
        if n() > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(n(), 1, "{:?}", srv.log());
    assert_eq!(srv.get("/ok.adp").body, "fine");
}

#[test]
fn adp_errorpage_strict_runs_once() {
    let srv = TestServer::start(
        "ns_param errorpage oops.adp\nns_param stricterror true",
        |home| {
            write_pages(
                home,
                &[
                    ("oops.adp", "[sorry]"),
                    ("err.adp", "x<% error one %>y"),
                    ("outer.adp", "a<% ns_adp_include err.adp %>b"),
                ],
            );
        },
    );
    assert_eq!(srv.get("/outer.adp").body, "ax[sorry]");
    let errors = srv.log().iter().filter(|l| l.contains("Error:")).count();
    assert_eq!(errors, 1, "{:?}", srv.log());
}

#[test]
fn adp_detailerror_logs_the_request_without_credentials() {
    const REQ: &str = "GET /err.adp?a=1 HTTP/1.0\r\nX-Trace: t1\r\n\
                       Cookie: sid=hunter2\r\nAuthorization: Basic aHVudGVyMg==\r\n\r\n";
    let page = |home: &std::path::Path| {
        write_pages(home, &[("err.adp", "<% error oops %>")]);
    };
    let srv = TestServer::start("ns_param displayerror true", page);
    let shown = srv.raw(REQ);
    let log = srv.log().join("\n");
    for text in [&shown, &log] {
        assert!(text.contains("while processing connection #"), "{text}");
        assert!(text.contains("GET /err.adp?a=1 HTTP/1.0"), "{text}");
        assert!(text.contains("X-Trace: t1"), "{text}");
        assert!(text.contains("Cookie: ***"), "{text}");
        assert!(text.contains("Authorization: ***"), "{text}");
        assert!(
            !text.contains("hunter2") && !text.contains("aHVu"),
            "{text}"
        );
    }

    let srv = TestServer::start("ns_param detailerror false", page);
    srv.raw(REQ);
    let log = srv.log().join("\n");
    assert!(log.contains("Error: oops"), "{log}");
    assert!(!log.contains("while processing connection"), "{log}");
}

#[test]
fn adp_trace() {
    let srv = TestServer::start("ns_param trace true\nns_param tracesize 5", |home| {
        write_pages(
            home,
            &[
                // The fifth byte is inside the two-byte "\u{e9}".
                (
                    "t.adp",
                    "abcd\u{e9}f<% set x 123456 %><% ns_adp_include in.adp %>",
                ),
                ("in.adp", "in"),
            ],
        );
    });
    srv.get("/t.adp");
    let log = srv.log();
    let has = |end: &str| log.iter().any(|l| l.trim_end().ends_with(end));
    for want in ["adp[1T]: abcd", "adp[1S]:  set", "adp[2T]: in"] {
        assert!(has(want), "{want}: {log:?}");
    }

    // Off by default, and switched per page with ns_adp_ctl.
    let srv = TestServer::start("", |home| {
        write_pages(
            home,
            &[(
                "t.adp",
                "one<% ns_adp_puts -nonewline [ns_adp_ctl trace 1][ns_adp_ctl trace][ns_adp_ctl detailerror] %>two",
            )],
        );
    });
    assert_eq!(srv.get("/t.adp").body, "one011two");
    let traced = |srv: &TestServer| srv.log().iter().filter(|l| l.contains("adp[")).count();
    assert_eq!(traced(&srv), 1, "{:?}", srv.log());
}

#[test]
fn adp_cachesize_bounds_the_page_cache() {
    let srv = TestServer::start("ns_param cachesize 250", |home| {
        let page = |c: &str| c.repeat(100);
        write_pages(
            home,
            &[
                ("a.adp", &page("a")),
                ("b.adp", &page("b")),
                ("c.adp", &page("c")),
                ("big.adp", &"d".repeat(300)),
            ],
        );
    });
    let cached = || -> Vec<String> {
        let server = srv.nsd.server("s1").unwrap();
        let tail = |p: &String| p.rsplit('/').next().unwrap().to_owned();
        server.adp_pages.keys(None).iter().map(tail).collect()
    };
    srv.get("/a.adp");
    srv.get("/b.adp");
    srv.get("/a.adp");
    assert_eq!(cached(), ["b.adp", "a.adp"]);
    // Room for two: the least recently used page goes.
    srv.get("/c.adp");
    assert_eq!(cached(), ["a.adp", "c.adp"]);
    // Larger than the cache: served, not kept.
    assert_eq!(srv.get("/big.adp").body.len(), 300);
    assert_eq!(cached(), ["a.adp", "c.adp"]);
    assert_eq!(srv.get("/b.adp").body, "b".repeat(100));
}

#[test]
fn connsperthread_is_the_default_for_maxconnections() {
    let maxconns = |extra: &str| {
        let srv = TestServer::start(&format!("ns_section ns/server/s1\n{extra}"), |_| {});
        srv.nsd.global.pools.default_pool().config().maxconns
    };
    assert_eq!(maxconns(""), 0);
    assert_eq!(maxconns("ns_param connsperthread 7"), 7);
    assert_eq!(
        maxconns("ns_param connsperthread 7\nns_param maxconnections 9"),
        9
    );
}

#[test]
fn keepalive_and_pipelining() {
    let srv = TestServer::start("", |home| {
        std::fs::write(home.join("servers/s1/pages/k.txt"), "k").unwrap();
    });
    let mut s = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(b"GET /k.txt HTTP/1.1\r\nHost: x\r\n\r\nGET /k.txt HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    assert_eq!(out.matches("HTTP/1.1 200 OK").count(), 2, "{out}");
    assert!(out.contains("Connection: keep-alive"));
    assert!(out.contains("Connection: close"));
}

#[test]
fn malformed_requests() {
    let srv = TestServer::start("", |_| {});
    assert!(srv.raw("BOGUS\r\n\r\n").contains("400"));
    let long = format!("GET /{} HTTP/1.0\r\n\r\n", "a".repeat(10_000));
    assert!(srv.raw(&long).contains("414"));
    let big = "POST / HTTP/1.0\r\nContent-Length: 99999999\r\n\r\n";
    assert!(srv.raw(big).contains("413"));
}

#[test]
fn chunked_streaming_output() {
    let srv = TestServer::start("", |home| {
        std::fs::write(
            home.join("servers/s1/pages/s.adp"),
            "one<% ns_adp_flush %>two",
        )
        .unwrap();
    });
    let raw = srv.raw("GET /s.adp HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert!(raw.contains("Transfer-Encoding: chunked"), "{raw}");
    assert!(raw.contains("3\r\none\r\n"));
    assert!(raw.ends_with("0\r\n\r\n"));
}

const GZIP_PROC: &str = r"
ns_register_proc GET /big big_proc
proc big_proc {} {
    ns_conn gzip 1
    ns_return 200 text/plain [string repeat x 10000]
}
";

fn gzip_server(modules: nsd::ModuleRegistry) -> TestServer {
    TestServer::start_with(
        "",
        |home| {
            let lib = home.join("servers/s1/modules/tcl");
            std::fs::create_dir_all(&lib).unwrap();
            std::fs::write(lib.join("big.tcl"), GZIP_PROC).unwrap();
        },
        modules,
    )
}

#[test]
fn no_gzip_without_gzip_proc() {
    // Ns_Gzip fails unless a module (nszlib) installed Ns_SetGzipProc.
    let srv = gzip_server(nsd::builtin_modules());
    let r = Response::parse(&srv.raw("GET /big HTTP/1.0\r\nAccept-Encoding: gzip\r\n\r\n"));
    assert_eq!(r.status, 200);
    assert_eq!(r.header("content-encoding"), None, "{r:?}");
    assert_eq!(r.body.len(), 10000);
}

#[test]
fn gzip_uses_installed_proc() {
    fn fake(data: &[u8], level: u32) -> std::io::Result<Vec<u8>> {
        Ok(format!("Z{level}:{}", data.len()).into_bytes())
    }
    let mut modules = nsd::builtin_modules();
    modules.register(
        "fakezlib",
        std::sync::Arc::new(|ctx: &nsd::ModuleContext<'_>| {
            ctx.global.set_gzip_proc(fake);
            Ok(())
        }),
    );
    let srv = TestServer::start_with(
        "ns_section ns/server/s1/modules\nns_param fakezlib fakezlib.so",
        |home| {
            let lib = home.join("servers/s1/modules/tcl");
            std::fs::create_dir_all(&lib).unwrap();
            std::fs::write(lib.join("big.tcl"), GZIP_PROC).unwrap();
        },
        modules,
    );
    let r = Response::parse(&srv.raw("GET /big HTTP/1.0\r\nAccept-Encoding: gzip\r\n\r\n"));
    assert_eq!(r.header("content-encoding"), Some("gzip"), "{r:?}");
    assert_eq!(r.body, "Z4:10000");
    let r = srv.get("/big");
    assert_eq!(r.header("content-encoding"), None, "no Accept-Encoding");
}

#[test]
fn close_bounds_queued_header_write_by_sendwait() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let closed = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&closed);
    let mut modules = nsd::builtin_modules();
    modules.register(
        "qh",
        Arc::new(move |ctx: &nsd::ModuleContext<'_>| {
            let flag = Arc::clone(&flag);
            if let Some(server) = ctx.server {
                nsd::op::register_request(
                    server,
                    "GET",
                    "/qh",
                    nsd::op::RequestEntry {
                        proc_: Arc::new(move |conn| {
                            // Headers far larger than the socket buffers,
                            // queued but never sent before Ns_ConnClose.
                            conn.set_header("X-Big", &"x".repeat(64 << 20));
                            conn.queue_headers(200);
                            conn.close();
                            flag.store(true, Ordering::SeqCst);
                            nsd::Status::Ok
                        }),
                        desc: "qh".into(),
                    },
                    ns_core::UrlFlags::default(),
                );
            }
            Ok(())
        }),
    );
    let srv = TestServer::start_with(
        "ns_section ns/server/s1/modules\nns_param qh qh.so\n\
         ns_section ns/server/s1/module/nssock\nns_param sendwait 1",
        |_| {},
        modules,
    );
    // A client that sends a request and then never reads.
    let mut s = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
    s.write_all(b"GET /qh HTTP/1.0\r\n\r\n").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while !closed.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        closed.load(Ordering::SeqCst),
        "Conn::close blocked on a client that does not read"
    );
    drop(s);
}

#[test]
fn driver_name_is_fixed_not_module_instance() {
    // Ns_DriverInit: drvPtr->name = init->name ("nssock"), module = the
    // instance name from the config.
    let srv = TestServer::start(
        "ns_section ns/server/s1/modules\nns_param web2 nssock.so\n\
         ns_section ns/server/s1/module/web2\nns_param port 0\n\
         ns_param address 127.0.0.1\nns_param hostname localhost",
        |home| {
            let lib = home.join("servers/s1/modules/tcl");
            std::fs::create_dir_all(&lib).unwrap();
            std::fs::write(
                lib.join("drv.tcl"),
                "ns_register_proc GET /drv drv_proc\n\
                 proc drv_proc {} { ns_return 200 text/plain [ns_conn driver] }\n",
            )
            .unwrap();
        },
    );
    let drivers = srv.nsd.drivers();
    let web2 = drivers
        .iter()
        .find(|d| d.info.module == "web2")
        .expect("web2 driver");
    assert_eq!(web2.info.name, "nssock");
    let mut s = TcpStream::connect(("127.0.0.1", web2.info.port())).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(b"GET /drv HTTP/1.0\r\n\r\n").unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    assert_eq!(Response::parse(&out).body, "nssock", "{out}");
}
