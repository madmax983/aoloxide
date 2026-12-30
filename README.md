# aoloxide

[![CI](https://github.com/madmax983/aoloxide/actions/workflows/ci.yml/badge.svg)](https://github.com/madmax983/aoloxide/actions/workflows/ci.yml)

AOLserver 4.5, the web server behind AOL's sites, ported from C to Rust.

You write pages and request handlers in Tcl, and they run inside a multithreaded server with shared
memory, database pools, a scheduler and TLS built in.  Config files, `ns_*` commands, ADP pages and
the Tcl library work as they did in AOLserver.  The C underneath them is gone, apart from Tcl itself.

```tcl
# home/servers/server1/modules/tcl/hello.tcl
ns_register_proc GET /hello hello

proc hello {} {
    ns_return 200 text/plain "Hello, [ns_queryget name world]! You are visitor [nsv_incr stats hits].\n"
}
```

## Quick start

You need Rust 1.85 or later and Tcl 8.6.

```sh
sudo apt-get install tcl8.6-dev      # macOS: brew install tcl-tk@8
git clone https://github.com/madmax983/aoloxide && cd aoloxide
cargo build --release
./target/release/nsd --install-home examples/home
./target/release/nsd -f -t examples/nsconfig.tcl
```

Open <http://127.0.0.1:8000/>.  The page is
[`examples/home/servers/server1/pages/index.adp`](examples/home/servers/server1/pages/index.adp): change it and reload.

**Next: [the guide](docs/guide.md)** builds a site from an empty directory, with a database, a password
and HTTPS, and shows how to run it in production.

## What is in it

| | |
|---|---|
| Pages | ADP templates (`<% %>`, `<%= %>`, your own tags), static files with an in-memory cache |
| Requests | procs, filters and traces by method and URL; HTTP/1.1 keep-alive, chunked bodies, uploads that spill to disk |
| State | variables shared between threads (`nsv`), caches, database pools |
| Background work | scheduled procs, threads, job queues, sockets, worker processes |
| Modules | `nssock` (HTTP), `nsssl` (TLS), `nslog` (access log), `nsperm` (passwords), `nscgi`, `nsdb` (SQLite), `nsext` (database daemons), `nsproxy` (worker processes), `nscp` (control port), `nszlib` (gzip) |

Every module and `ns_*` command of AOLserver 4.5 is ported.  C modules do not load, SQLite is the only
built-in database driver, and a few settings are
[accepted but not used yet](docs/configuration.md#accepted-but-not-used-yet).
[porting.md](docs/porting.md) lists every deliberate difference.

## How it works

```mermaid
flowchart LR
    C[client] -->|TCP| D["driver<br/>(async, tokio)"]
    D -->|"whole request"| Q["thread pool<br/>and limits"]
    Q --> R["filters, passwords,<br/>request proc"]
    R --> I["Tcl or ADP, in the<br/>thread's own interpreter"]
    R --> F[static file]
    I -->|response| C
    F -->|response| C
```

Async tasks hold the connections, so an idle one costs no thread.  Once a request has arrived in full, one
thread runs it from start to finish, and your code can block without any ceremony.  The reasons are in
[docs/adr](docs/adr).

## Speed

Against the C original with the same config, aoloxide serves 5–30% more requests per second for Tcl procs
and static files.  ADP throughput is level, at 20–25% more CPU per page.  An axum server doing the same work
is several times faster than either, except on static files read from disk.
[docs/benchmarks.md](docs/benchmarks.md) has the numbers and explains them.

## Documentation

| | |
|---|---|
| [Guide](docs/guide.md) | build a site and run it |
| [Configuration](docs/configuration.md) | every setting and its default |
| [Porting notes](docs/porting.md) | which C file went where, and what behaves differently |
| [Decisions](docs/adr) | why it is built this way |
| [Benchmarks](docs/benchmarks.md) | how fast, and where the time goes |
| [aimoxide](https://github.com/madmax983/aimoxide) | an instant messenger built on aoloxide |

## Working on aoloxide

| Path | What |
|---|---|
| `crates/ns-core` | data structures and HTTP utilities that know nothing about Tcl |
| `crates/ns-script`, `crates/ns-tcl` | the scripting interface every command is written against, and Tcl 8.6 behind it |
| `crates/nsd` | the server: drivers, pools, requests, ADP, commands |
| `crates/ns*` | one crate for each module, and `nspd` for writing database daemons |
| `crates/aoloxide` | the `nsd` program |
| `verus/` | proofs of the core invariants, checked with [Verus](https://github.com/verus-lang/verus) in CI |
| `bench/` | the benchmark |

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
git config core.hooksPath .githooks      # format, lint and test before each commit
```

[CLAUDE.md](CLAUDE.md) has the rules for changes and the remaining commands.

## License

AOLserver's own terms, since this is a derivative work and ships its Tcl library: the AOLserver Public License
(MPL 1.1) or the GPL, version 2 or later.  See [LICENSE](LICENSE).
