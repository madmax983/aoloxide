# The aoloxide guide

This guide takes you from an empty directory to a small site with templates, a database, a
password-protected page and HTTPS, and then covers running it for real.  It assumes you can read a
little Tcl and have never used AOLserver.  If you have, start at
[Coming from AOLserver](#coming-from-aolserver).

1. [Install](#1-install)
2. [Create a site](#2-create-a-site)
3. [Write pages](#3-write-pages)
4. [Handle requests in Tcl](#4-handle-requests-in-tcl)
5. [Share data between requests](#5-share-data-between-requests)
6. [Use a database](#6-use-a-database)
7. [Run work in the background](#7-run-work-in-the-background)
8. [Require a password](#8-require-a-password)
9. [Serve HTTPS](#9-serve-https)
10. [Look inside a running server](#10-look-inside-a-running-server)
11. [Run in production](#11-run-in-production)
12. [Host several sites](#12-host-several-sites)
13. [Extend it in Rust](#13-extend-it-in-rust)
14. [Coming from AOLserver](#coming-from-aolserver)
15. [Troubleshooting](#troubleshooting)

Every setting used here, and the ones that are not, are in the
[configuration reference](configuration.md).

## 1. Install

You need Rust 1.85 or later and the Tcl 8.6 development files.

```sh
sudo apt-get install tcl8.6-dev      # Debian, Ubuntu
brew install tcl-tk@8                # macOS: plain tcl-tk is Tcl 9 and does not link
```

If the build cannot find Tcl, set `TCL_LIB_DIR` (the directory) and `TCL_LIB_NAME` (the library).

```sh
git clone https://github.com/madmax983/aoloxide
cd aoloxide
cargo build --release
export PATH="$PWD/target/release:$PATH"
nsd -V
```

The build makes three programs: `nsd` is the server, `nsproxy` is the worker that the
[nsproxy module](#isolate-risky-code) starts, and `nssqlitepd` is a database daemon most sites do not need.

## 2. Create a site

A site is a config file and a **home**: a directory with the Tcl library, the logs and one directory
per virtual server.  `--install-home` creates it.

```sh
mkdir mysite && cd mysite
nsd --install-home home
mkdir -p home/servers/main/pages home/servers/main/modules/tcl
```

```text
mysite/
├── nsconfig.tcl                 the config file, which you write next
└── home/
    ├── bin/init.tcl             starts every interpreter; leave it alone
    ├── modules/tcl/             the Tcl library that ships with the server
    ├── log/                     server.log and nsd.pid
    └── servers/main/
        ├── pages/               what the web sees
        └── modules/tcl/         your Tcl code, loaded at startup
```

The config file is a Tcl script.  `ns_section` opens a section and `ns_param` sets a value in it.

`nsconfig.tcl`

```tcl
set root [file dirname [ns_info config]]
set home $root/home

ns_section "ns/parameters"
    ns_param home $home

ns_section "ns/mimetypes"
    ns_param .adp "text/html; charset=utf-8"

# One line per virtual server: its name, and a description.
ns_section "ns/servers"
    ns_param main "My site"

# Without these three, text is ISO-8859-1.
ns_section "ns/server/main"
    ns_param urlcharset utf-8
    ns_param inputcharset utf-8
    ns_param outputcharset utf-8

# Run *.adp files as pages.
ns_section "ns/server/main/adp"
    ns_param map "/*.adp"

ns_section "ns/server/main/modules"
    ns_param nssock nssock.so
    ns_param nslog nslog.so

ns_section "ns/server/main/module/nssock"
    ns_param address 127.0.0.1
    ns_param port 8000
```

`nssock` listens for HTTP and `nslog` writes an access log.  Modules are compiled into `nsd`; the
`.so` names are what AOLserver used, and only the name matters.

`home/servers/main/pages/index.adp`

```html
<h1>It works</h1>
<p>The time is <%= [ns_fmttime [ns_time] "%H:%M:%S"] %>.</p>
```

Check the config, then start the server in the foreground.  `Ctrl-C` stops it.

```sh
nsd -c -t nsconfig.tcl
nsd -f -t nsconfig.tcl
```

Open <http://127.0.0.1:8000/>.  Without `address`, the server listens on every interface.

**When to restart.**  Pages are read again when they change, so edit and reload.  The config file and
the code in `modules/tcl` are read once, at startup.

## 3. Write pages

An ADP page is HTML with Tcl in it.  `<% ... %>` runs a script and `<%= ... %>` inserts a value.  A
file without them is just a file, and anything else in `pages/` is served as it is.

`home/servers/main/pages/hello.adp`

```html
<%
    set name [ns_queryget name "world"]
    set fruits {apple banana cherry}
%>
<p>Hello, <%= [ns_quotehtml $name] %>!</p>
<ul>
<% foreach fruit $fruits { ns_adp_puts "<li>$fruit</li>" } %>
</ul>
<% ns_adp_include footer.adp "the hello page" %>
```

`home/servers/main/pages/footer.adp`

```html
<% ns_adp_bind_args where %>
<hr><p>You are on <%= $where %>.</p>
```

Try <http://127.0.0.1:8000/hello.adp?name=Ada>.

> **Escape what users send.**  Nothing is escaped for you.  Put every value that came from outside
> through `ns_quotehtml` on its way into HTML.

Each `<% %>` block is a complete script, so a loop has to open and close inside one block (unless
`singlescript` is on, which joins the page into one script).  Variables
last until the end of the page.  An included page has its own variables and gets values as arguments.

**Errors.**  When a script fails, the error goes to the server log and the rest of the page is still
sent, with status 200.  While developing, show errors in the page:

```tcl
ns_section "ns/server/main/adp"
    ns_param displayerror true
```

Leave that off in production, because it shows visitors your code.  There, set `errorpage` to the
absolute path of a page with an apology, which runs at the point where the script failed.

**Your own tags.**  Register a tag from a file in `modules/tcl`, and any page can use it:

`home/servers/main/modules/tcl/tags.tcl`

```tcl
ns_register_adptag price price_tag

proc price_tag {attrs} {
    return "<b>$[format %.2f [ns_set iget $attrs amount]]</b>"
}
```

`home/servers/main/pages/price.adp`

```html
<p>Coffee: <price amount="3.5"></p>
```

**Include a file you do not trust.**  With `ns_adp_ctl safe` on, the scripts written in included files
are dropped, and only the text and your registered tags are left:

```html
<% ns_adp_ctl safe 1; ns_adp_include uploaded.adp; ns_adp_ctl safe 0 %>
```

`ns_adp_safeeval $text` does the same for a string.  The HTML itself is not checked.

**Keep the output of a slow page.**  `ns_adp_include -cache` runs a page once and replays its output
for a number of seconds:

`home/servers/main/pages/news.adp`

```html
<% ns_adp_include -cache 60 headlines.adp %>
```

`home/servers/main/pages/headlines.adp`

```html
<p>Built at <%= [ns_fmttime [ns_time] %H:%M:%S] %></p>
<% ns_adp_include -nocache clock.adp %>
```

`home/servers/main/pages/clock.adp`

```html
<p>Now it is <%= [ns_fmttime [ns_time] %H:%M:%S] %></p>
```

Reload `/news.adp`: only the second time changes, because a `-nocache` include inside a cached page
runs on every request.  Everyone gets the same copy, whatever arguments, query or cookies they send,
so never cache a page that shows something private.  Editing the file starts a new copy.

## 4. Handle requests in Tcl

For anything that is not a page, register a proc for a method and a URL.

`home/servers/main/modules/tcl/app.tcl`

```tcl
ns_register_proc GET /greet greet

proc greet {} {
    # /greet/ada gives "greet ada"
    set who [lindex [ns_conn urlv] 1]
    if {$who eq ""} {
        ns_return 400 text/plain "Say who: /greet/<name>\n"
        return
    }
    ns_return 200 text/plain "Hello, $who!\n"
}
```

Restart, then:

```sh
curl http://127.0.0.1:8000/greet/ada
```

A registration covers everything below its URL, so `/greet` also gets `/greet/ada`.  Use
`ns_register_proc -noinherit` for that URL only.  The most specific registration wins.

What you will use most:

| To | Use |
|---|---|
| read a query or form field | `ns_queryget name ?default?` |
| read a request header | `ns_set iget [ns_conn headers] user-agent` |
| read the raw body | `ns_conn content` |
| find an uploaded file | `ns_queryget field` for its name, `ns_getformfile field` for its temp file |
| set a response header | `ns_set put [ns_conn outputheaders] X-Name value`, before you respond |
| respond | `ns_return status type body` |
| send a file | `ns_returnfile 200 text/plain /path/to/file` |
| redirect | `ns_returnredirect /elsewhere` |
| refuse | `ns_returnnotfound`, `ns_returnforbidden`, `ns_returnbadrequest reason` |
| stream | `ns_headers 200 text/plain`, then `ns_write` for each piece |

A proc that raises an error, or ends without responding, gives the client a 500.

**Filters** run before or after request procs, for every URL that matches a pattern.  This one adds a
header to every response:

`home/servers/main/modules/tcl/filters.tcl`

```tcl
foreach method {GET HEAD POST} {
    ns_register_filter preauth $method /* security_headers
}

proc security_headers {why} {
    ns_set put [ns_conn outputheaders] X-Content-Type-Options nosniff
    return filter_ok
}
```

Return `filter_ok` to go on, `filter_break` to skip the remaining filters of this stage, or
`filter_return` when the filter has already sent the response.  The stages are `preauth`, `postauth`
and `trace`, which runs after the response.

## 5. Share data between requests

Each request runs on a thread with its own Tcl interpreter, and global variables are cleared after
every request.  To keep something, choose where it lives:

| | Lives | Good for |
|---|---|---|
| `nsv_set`, `nsv_get`, `nsv_incr` | until the server stops | counters, flags, small tables |
| `ns_cache` | until it expires or is pushed out | results that are slow to compute |
| a database | for good | everything you cannot lose |

`home/servers/main/modules/tcl/shared.tcl`

```tcl
ns_cache create reports -size 1000000 -timeout 60

ns_register_proc GET /report report

proc report {} {
    set hits [nsv_incr stats hits]
    # The script runs only when "daily" is not in the cache.
    set body [ns_cache eval reports daily {
        slow_report
    }]
    ns_return 200 text/plain "$body (request $hits)\n"
}

proc slow_report {} {
    after 500
    return "built at [ns_fmttime [ns_time] %H:%M:%S]"
}
```

The first request takes half a second and the next ones, for a minute, take none.  Each `nsv` command
is atomic, so use `nsv_incr` rather than a get and a set.

## 6. Use a database

`nsdb` keeps pools of open connections and comes with a driver for SQLite.  Add this to the end of
`nsconfig.tcl`.  You can open a section again to add to it.

`nsconfig.tcl` (add)

```tcl
ns_section "ns/server/main/modules"
    ns_param nsdb nsdb.so

ns_section "ns/db/drivers"
    ns_param sqlite nssqlite.so
ns_section "ns/db/pools"
    ns_param main "The site's data"
ns_section "ns/db/pool/main"
    ns_param driver sqlite
    ns_param datasource $root/data/site.db
    ns_param connections 5

# Which pools this server may use.
ns_section "ns/server/main/db"
    ns_param pools main
    ns_param defaultpool main
```

```sh
mkdir data
```

Here is a guestbook.  The Tcl file creates the table and takes new entries:

`home/servers/main/modules/tcl/guestbook.tcl`

```tcl
ns_atstartup guestbook_setup
ns_register_proc POST /guestbook/sign guestbook_sign

proc guestbook_setup {} {
    set db [ns_db gethandle]
    ns_db dml $db "create table if not exists guestbook (
        id integer primary key, name text not null, message text not null)"
    ns_db releasehandle $db
}

proc guestbook_sign {} {
    set name [string trim [ns_queryget name]]
    set message [string trim [ns_queryget message]]
    if {$name eq "" || $message eq ""} {
        ns_returnbadrequest "Please fill in both fields."
        return
    }
    set db [ns_db gethandle]
    ns_db dml $db "insert into guestbook (name, message)
        values ([ns_dbquotevalue $name], [ns_dbquotevalue $message])"
    ns_db releasehandle $db
    ns_returnredirect /guestbook.adp
}
```

The page shows them:

`home/servers/main/pages/guestbook.adp`

```html
<h1>Guestbook</h1>
<%
    set db [ns_db gethandle]
    set row [ns_db select $db "select name, message from guestbook order by id desc limit 50"]
    while {[ns_db getrow $db $row]} {
        ns_adp_puts "<p><b>[ns_quotehtml [ns_set get $row name]]</b>:
            [ns_quotehtml [ns_set get $row message]]</p>"
    }
    ns_db releasehandle $db
%>
<form method="post" action="/guestbook/sign">
  <input name="name" placeholder="Name">
  <input name="message" placeholder="Message">
  <button>Sign</button>
</form>
```

> **Quote what users send.**  There are no bound parameters.  Put every text value through
> `ns_dbquotevalue`, which adds the quotes itself, and check that a number is a number.

| To | Use |
|---|---|
| change data | `ns_db dml $db sql` |
| read many rows | `ns_db select`, then `ns_db getrow` until it returns 0 |
| read exactly one row | `ns_db 1row $db sql`, an error if there is not exactly one |
| read a row that may be missing | `ns_db 0or1row $db sql`, empty if there is none |

A thread can hold handles from a pool only once at a time.  If you need two, ask for both together:
`ns_db gethandle main 2`.  Handles you forget are returned when the request ends.

## 7. Run work in the background

`home/servers/main/modules/tcl/jobs.tcl`

```tcl
ns_schedule_proc -thread 3600 hourly
ns_schedule_daily -thread 3 30 nightly
ns_register_proc POST /rebuild rebuild

proc hourly {} { ns_log notice "another hour" }
proc nightly {} { ns_log notice "it is 03:30" }

# Answer now, work later.
proc rebuild {} {
    ns_thread begindetached {
        after 100
        nsv_set stats rebuilt [ns_time]
        ns_log notice "rebuild finished"
    }
    ns_return 202 text/plain "started\n"
}
```

`-thread` gives a job its own thread.  Without it, jobs share one, and a slow job delays the others.

To call another server, `ns_httpget http://example.com/` returns the body.  It speaks plain HTTP only.
For HTTPS, run `curl`: `exec curl -sS --max-time 10 $url`.

### Isolate risky code

`nsproxy` runs Tcl in separate processes, so a crash or an endless loop cannot take the server down.
Add `ns_param nsproxy nsproxy.so` to the `modules` section and keep the `nsproxy` program next to
`nsd`.

```tcl
ns_proxy config work -evaltimeout 5000

set worker [ns_proxy get work]
set answer [ns_proxy eval $worker {expr {6 * 7}}]
ns_proxy release $worker
```

The default `-evaltimeout` is half a second.

## 8. Require a password

`nsperm` checks passwords before a request runs.

`nsconfig.tcl` (add)

```tcl
ns_section "ns/server/main/modules"
    ns_param nsperm nsperm.so
```

It reads three files from `home/servers/main/modules/nsperm`.  Make a password hash first:

```sh
mkdir -p home/servers/main/modules/nsperm home/servers/main/pages/admin
perl -e 'print crypt("s3cret", "ab"), "\n"'
```

`home/servers/main/modules/nsperm/passwd` has a name, a hash and five more colons:

```text
ada:abhWCwoTZY2c6:::::
```

`home/servers/main/modules/nsperm/group` has a name and its members:

```text
staff:::ada
```

`home/servers/main/modules/nsperm/perms` says who may use what:

```text
allowgroup inherit GET /admin staff
```

`home/servers/main/pages/admin/index.adp`

```html
<p>Welcome, <%= [ns_quotehtml [ns_conn authuser]] %>.</p>
```

A `GET` rule covers every method, so `curl -X POST http://127.0.0.1:8000/admin/` needs the password too.
A rule for another method covers only that method.  At the same URL or beneath it, it replaces the `GET`
rule for that method; above it, both apply.

To let anyone `POST` to one URL under `/admin`, such as a webhook, add a rule that denies only a user
nobody uses, and the anonymous user, whose name is `""`:

```text
denyuser inherit POST /admin/hook nobody
```

`passwd` (add)

```text
""::::::
```

> **The anonymous user passes every `deny` rule** that does not name it.  Pages with `allow` rules still
> ask for a password.

> **AOLserver differs.**  There a rule covers one method, and a method without a rule is open.

The passwords are DES `crypt` hashes, as in AOLserver.  They ignore everything after the eighth
character and are quick to crack, so treat `passwd` as a secret.  Basic authentication sends the
password with every request, so use it over HTTPS.

## 9. Serve HTTPS

`nsssl` is `nssock` with TLS.  For a test certificate:

```sh
mkdir -p home/servers/main/modules/nsssl
openssl req -x509 -newkey rsa:2048 -nodes -days 365 -subj /CN=localhost \
    -keyout home/servers/main/modules/nsssl/key.pem \
    -out home/servers/main/modules/nsssl/cert.pem
```

`nsconfig.tcl` (add)

```tcl
ns_section "ns/server/main/modules"
    ns_param nsssl nsssl.so

ns_section "ns/server/main/module/nsssl"
    ns_param address 127.0.0.1
    ns_param port 8443
    ns_param certfile cert.pem
    ns_param keyfile key.pem
```

```sh
curl -k https://localhost:8443/greet/ada
```

For a real certificate, `certfile` is the full chain and both paths can be absolute.  The files are
read at startup, so restart after a renewal.  If `certfile` is missing, the server logs a warning and
starts without HTTPS.

Behind a proxy that handles TLS, keep `nssock` and set its `location` to the public address, such as
`https://example.com`, so that redirects point there.

## 10. Look inside a running server

`nscp` is a Tcl prompt into the live server.

`nsconfig.tcl` (add)

```tcl
ns_section "ns/server/main/modules"
    ns_param nscp nscp.so

ns_section "ns/server/main/module/nscp"
    ns_param address 127.0.0.1
    ns_param port 9999

# name:hash, with a hash made as in chapter 8.
ns_section "ns/server/main/module/nscp/users"
    ns_param user "ada:abhWCwoTZY2c6"
```

Connect with `telnet 127.0.0.1 9999` or `nc 127.0.0.1 9999`, log in, and ask:

```tcl
ns_info uptime
ns_server active
ns_pools get default
nsv_array get stats
exit
```

You can load changed code without a restart.  Each thread picks it up on its next request, soon after:

```tcl
ns_eval {source /path/to/mysite/home/servers/main/modules/tcl/app.tcl}
```

> **Keep `address` at 127.0.0.1.**  Whoever logs in can run any command as the server's user, and the
> connection is not encrypted.  From elsewhere, use an SSH tunnel.

## 11. Run in production

**Start it.**  Run `nsd -f` under a supervisor as an ordinary user.  With systemd:

```ini
[Unit]
Description=mysite
After=network.target

[Service]
User=mysite
ExecStart=/opt/aoloxide/bin/nsd -f -t /srv/mysite/nsconfig.tcl
ExecReload=/bin/kill -HUP $MAINPID
AmbientCapabilities=CAP_NET_BIND_SERVICE
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

`CAP_NET_BIND_SERVICE` lets it use ports 80 and 443.  The user must be able to write to `home/log`,
`home/servers/main/modules/nslog` and `data`.

| Option | Runs in | Logs to |
|---|---|---|
| `-f` | foreground | standard error |
| `-d` | foreground | standard error, with debug messages |
| `-i` | foreground | `home/log/server.log` |
| none | background | `home/log/server.log` |

**Stop it.**  `SIGTERM` finishes the running requests, for up to `shutdowntimeout` seconds (20).

**Logs.**  The access log is `home/servers/main/modules/nslog/access.log`, in Apache's combined format.
It is rolled every midnight and 100 old files are kept.  `SIGHUP` rolls `server.log`, and also the
access log if you set `rollonsignal`.

**Size it.**  The defaults suit a small site:

| Setting | Default | What it limits |
|---|---|---|
| `maxthreads` in `ns/server/main` | 10 | requests running at once |
| `maxsock` in `module/nssock` | 100 | open client connections, idle ones included |
| `ns_limits set default -maxwait` | 100 | requests waiting for a thread; the rest get a 503 |
| `ns_limits set default -maxupload` | 10 MB | the size of a request body; larger ones get a 413 |

`ns_limits` is a Tcl command, so call it from a file in `modules/tcl`.  A streaming response holds its
thread until it ends.  If a slow part of the site starves the rest, give it its own threads:

`home/servers/main/modules/tcl/tuning.tcl`

```tcl
ns_limits set default -maxupload 50000000

ns_pools set slow -maxthreads 4
ns_pools register slow [ns_info server] GET /report
```

**Compress.**  Load `nszlib`, and set `gzip` to `true` in `ns/server/main/adp` for pages.  In a request
proc, call `ns_conn gzip 1` before `ns_return`.  Responses of 4 KB or less are sent as they are.

**Before you go live:**

- `displayerror` is off.
- `nscp` listens on 127.0.0.1 only, or is not loaded.
- Every protected URL has rules for `GET`, `HEAD` and `POST`.
- The config, `passwd` and the database are outside `pages/`.

## 12. Host several sites

Each line in `ns/servers` is a virtual server with its own pages, Tcl code, interpreters and `nsv`
data.  To share one port, load `nssock` for the whole process and map host names to servers:

```tcl
ns_section "ns/servers"
    ns_param main "Main"
    ns_param blog "Blog"

ns_section "ns/modules"
    ns_param nssock nssock.so

ns_section "ns/module/nssock"
    ns_param port 80
    ns_param defaultserver main

ns_section "ns/module/nssock/servers"
    ns_param main example.com
    ns_param main www.example.com
    ns_param blog blog.example.com
```

Remove `nssock` from each server's own `modules` section.  Names must equal the `Host` header, port
included, so on port 8000 write `blog.example.com:8000`.  Anything else goes to `defaultserver`.

## 13. Extend it in Rust

A module is a crate linked into your own server binary.  It can add Tcl commands, request handlers,
filters and drivers.  This one adds a command and a URL:

`Cargo.toml`

```toml
[package]
name = "myserver"
version = "0.1.0"
edition = "2021"

[dependencies]
anyhow = "1"
aoloxide = { git = "https://github.com/madmax983/aoloxide" }
nsd = { git = "https://github.com/madmax983/aoloxide" }
ns-core = { git = "https://github.com/madmax983/aoloxide" }
ns-script = { git = "https://github.com/madmax983/aoloxide" }
```

`src/main.rs`

```rust
use std::sync::Arc;

use anyhow::{Context, Result};
use ns_core::UrlFlags;
use ns_script::{command, wrong_args};
use nsd::op::{register_request, RequestEntry};
use nsd::{ModuleContext, Nsd, NsdOptions, NsError, Status};

fn init(ctx: &ModuleContext<'_>) -> Result<(), NsError> {
    let server = ctx
        .server
        .ok_or_else(|| NsError::Config("shout must be a per-server module".into()))?;

    // A Tcl command: [shout hello] gives HELLO!
    server.add_command(
        "shout",
        command(|_interp, argv| match argv {
            [_, text] => Ok(format!("{}!", text.to_uppercase())),
            _ => Err(wrong_args(argv, 1, "text")),
        }),
    );

    // A URL, answered without any Tcl.
    register_request(
        server,
        "GET",
        "/native",
        RequestEntry {
            proc_: Arc::new(|conn| {
                // An error here means the client has gone.
                let _ = conn.return_html(200, "<p>Hello from Rust</p>");
                Status::Ok
            }),
            desc: "shout native".into(),
        },
        UrlFlags::INHERIT,
    );
    Ok(())
}

fn main() -> Result<()> {
    let config = std::env::args().nth(1).context("usage: myserver <nsconfig.tcl>")?;
    let mut opts = NsdOptions::from_file(config)?;
    opts.log_stderr = true;
    opts.modules = aoloxide::modules();
    opts.modules.register("shout", Arc::new(init));

    let server = Nsd::new(opts)?;
    server.install_signal_handlers();
    server.start()?;
    server.wait();
    server.shutdown();
    Ok(())
}
```

Load it with `ns_param shout shout.so` in the `modules` section.  In a real project, pin a `rev` for the
four `git` dependencies.

- A command must not hold a borrow of the connection while it evaluates Tcl, because the script may
  use the connection too.
- `ctx.config_path()` is the module's config section, to read with `ctx.global.config`.
- [`crates/nszlib`](../crates/nszlib/src/lib.rs) is a small module to copy from, and
  [aimoxide](https://github.com/madmax983/aimoxide) is a whole application.

## Coming from AOLserver

Your config file, Tcl library and ADP pages should run as they are.  What to check:

- **C modules do not load.**  The modules that came with AOLserver 4.5 are built in.  Others have to be
  ported to Rust ([ADR 0004](adr/0004-modules-statically-linked.md)).
- **Databases.**  SQLite is the only built-in driver.  `nsext` can talk to any daemon that speaks
  AOLserver's external driver protocol, and [`nspd`](../crates/nspd) is the library to write one with.
- **TLS** uses rustls, for `nsssl` and `nsopenssl`.  Only `certfile` and `keyfile` are read, and there
  are no cipher strings or client certificates.
- **Tcl is 8.6**, whatever your old server used.
- **HTTP/1.1 connections stay open** unless the client asks to close them.
- **`+` in a path is a plus.**  In a query it is still a space.

Every deliberate difference is listed in [porting.md](porting.md#intentional-deviations).

## Troubleshooting

| You see | Because |
|---|---|
| `no such module` at startup | The name is misspelled, or it is a C module. |
| An ADP page shows its source | `ns/server/<name>/adp` has no `map "/*.adp"`. |
| A page stops halfway or misses a part, with status 200 | A script failed.  Look in the log, or set `displayerror`. |
| `Server Error` | The proc failed, and the reason is in the log, or it sent no response. |
| `invalid command name` for your own proc | Its file failed to load, which the log shows at startup, or you did not restart. |
| Accented letters are garbled | The three `charset` settings are missing. |
| Your 404 page arrives with status 200 | `ns/server/<name>/redirects` sends the page as an ordinary one.  Point it at a proc that calls `ns_return 404`. |
| `db handle limit exceeded` | The thread already holds a handle from that pool. |
| 503 under load | More than `maxwait` requests are queued. |
