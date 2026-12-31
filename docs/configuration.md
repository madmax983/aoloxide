# Configuration reference

The settings aoloxide reads, with their defaults.  To learn how they fit together, read
[the guide](guide.md) first.

The config file is a Tcl script, so it can use variables, `if`, `$env(NAME)` and `source`.

```tcl
ns_section "ns/server/main"     ;# opens a section, or opens it again
    ns_param maxthreads 20      ;# sets a value in it
```

- Section and parameter names ignore case.  In the tables, `S` is the name of a virtual server.
- If a parameter is set twice, the first one wins, except where a table says it can repeat.
- Booleans are `true`/`false`, `on`/`off`, `yes`/`no` or `1`/`0`.  Times are in seconds, sizes in bytes.
- An unknown parameter is ignored without a warning, so check the spelling first.
- `nsd -c -t file` checks that the script runs, not that the names in it exist.
- While the config runs, `[ns_info config]` is its path and `[ns_info hostname]` the host name.
  Arguments after `--` on the command line are in `$argv`.

## Process

### `ns/parameters`

| Parameter | Default | |
|---|---|---|
| `home` | the directory above the one that holds `nsd` | The server home. |
| `serverlog` | `server.log` | The server log; relative to `home/log`. |
| `pidfile` | `home/log/nsd.pid` | |
| `lognotice` | `true` | Log notices. |
| `logdebug`, `debug` | `false` | Log debug messages. |
| `logdev` | `false` | Log development messages. |
| `logusec` | `false` | Add microseconds to log times. |
| `logexpanded` | `false` | Spread each log entry over several lines. |
| `logroll` | `true` | Roll the server log on `SIGHUP`. |
| `logmaxbackup` | `10` | Rolled server logs to keep. |
| `shutdowntimeout` | `20` | How long a shutdown waits for running work. |
| `schedmaxelapsed` | `2` | Warn when a scheduled proc runs longer than this. |
| `listenbacklog` | `32` | The backlog of listening sockets. |
| `hostname`, `address` | detected, `127.0.0.1` | What `ns_info` reports. |
| `urlcharset`, `inputcharset`, `outputcharset` | none | Defaults for servers that do not set their own. |
| `smtphost`, `smtpport`, `smtptimeout` | `localhost`, `25`, `60` | Used by `ns_sendmail`. |

### `ns/servers`

One line per virtual server: `ns_param S "description"`.

### `ns/modules`

Modules for the whole process rather than one server.  Use it for a socket driver that
[several servers share](guide.md#12-host-several-sites).

### `ns/mimetypes`

`ns_param .ext type` sets the type of an extension, `default` that of an unknown one, and `noextension`
that of a file without one.

## Server

### `ns/server/S`

| Parameter | Default | |
|---|---|---|
| `pageroot` | `home/servers/S/pages` | Where files are served from. |
| `directoryfile` | `index.adp,index.tcl,index.html,index.htm` | Index files, in order. |
| `urlcharset` | none | Decodes URLs. |
| `inputcharset` | `outputcharset` | Decodes form fields. |
| `outputcharset` | none | Encodes text responses. |
| `minthreads` | `0` | Connection threads to keep. |
| `maxthreads` | `10` | Connection threads at most. |
| `threadtimeout` | `30` | How long an extra thread stays idle before it exits. |
| `maxconnections` | `connsperthread`, or `0` | Requests a thread serves before it is replaced; 0 is no limit. |
| `realm` | `S` | The realm in password prompts. |
| `enabletclpages` | `false` | Run `*.tcl` files under the page root as pages. |
| `gzip` | `true` | Allow compression for responses that ask for it. |
| `gzipmin` | `4096` | Compress only responses larger than this. |
| `gziplevel` | `4` | 0 to 9. |
| `checkmodifiedsince` | `true` | Answer `If-Modified-Since` with 304. |
| `chunked` | `true` | Allow chunked responses. |
| `errorminsize` | `514` | Pad error pages to this size. |
| `noticedetail` | `true` | Show the server's name and address on error pages. |
| `headercase` | `preserve` | `preserve`, `tolower` or `toupper`. |

### `ns/server/S/modules`

`ns_param name file` loads a module.  The file name without its directory and extension picks the
module: `nssock`, `nsssl` (also `nsopenssl`), `nslog`, `nsperm`, `nscgi`, `nsdb`, `nsext`, `nsproxy`,
`nscp` or `nszlib`.  Its section is `ns/server/S/module/name`, so one module can be loaded twice under
two names.

`ns_param name tcl` loads no code.  It sources the Tcl files in `home/servers/S/modules/tcl/name` and
`home/modules/tcl/name`.

### `ns/server/S/fastpath`

| Parameter | Default | |
|---|---|---|
| `cache` | `true` | Keep small files in memory. |
| `cachemaxsize` | `5120000` | Size of that cache. |
| `cachemaxentry` | a tenth of `cachemaxsize` | The largest file to keep. |
| `directorylisting` | `none` | `simple` or `fancy` lists directories that have no index file. |
| `hidedotfiles` | `true` | Leave dot files out of listings. |
| `directoryproc`, `directoryadp` | none | Your own listing. |
| `map` | none | Can repeat.  A URL to serve as files. |

`pageroot` and `directoryfile` can also be set here, and win over `ns/server/S`.

### `ns/server/S/adp`

| Parameter | Default | |
|---|---|---|
| `map` | none | Can repeat.  URLs to run as pages, such as `/*.adp`.  A number after the URL, as in `/news/*.adp 60`, keeps each page's output for that many seconds, whatever the query or cookies: use it only for pages that are the same for everyone, and not with `startpage`. |
| `displayerror` | `false` | Show script errors in the page. |
| `detailerror` | `true` | Log the request line and headers with an error.  Cookies and passwords are masked. |
| `errorpage` | none | A page to run, inside the page that failed, after each script error.  Its first argument is the error message.  Use an absolute path: a relative one starts at the directory of the page that failed. |
| `stricterror` | `false` | Stop the page at the first error. |
| `startpage` | none | A page to run in place of every page.  Its first argument is the path of the page asked for, for it to include. |
| `gzip` | `false` | Compress pages.  Needs `nszlib`. |
| `bufsize` | `1024000` | Output held before it is sent. |
| `cachesize` | `5120000` | Parsed pages to keep, by the size of their files; 0 is no limit. |
| `trace` | `false` | Log every block of a page before it runs. |
| `tracesize` | `40` | How much of each block to log. |
| `trimspace` | `false` | Trim white space at the start of text blocks. |
| `singlescript` | `false` | Turn the whole page into one script, so that a loop can open in one `<% %>` block and close in another.  A page can switch it for the files it includes with `ns_adp_ctl singlescript`. |
| `safeeval` | `false` | Drop the scripts written in pages.  Registered tags still run.  A page can switch it for the files it includes with `ns_adp_ctl safe`. |
| `enableexpire` | `false` | Send `Expires: now`. |
| `autoabort` | `true` | Stop the page when the client has gone. |

### `ns/server/S/tcl`

| Parameter | Default | |
|---|---|---|
| `library` | `home/servers/S/modules/tcl` | The server's own Tcl files. |
| `initfile` | `home/bin/init.tcl` | |
| `nsvbuckets` | `8` | Locks that `nsv` arrays are spread over. |
| `errorpage` | none | The error page for `*.tcl` pages. |

### `ns/server/S/redirects`

`ns_param 404 /missing.html` answers that status with another URL.  The response has the status of the
page it finds, which is 200 for a file.

## Modules

Unless noted, the section is `ns/server/S/module/<name>`.

### nssock and nsssl

| Parameter | Default | |
|---|---|---|
| `address` | all interfaces | The address to listen on. |
| `port` | `80`, `443` for nsssl | |
| `hostname` | `address`, or the host name | The name in redirects and links. |
| `location` | made from `hostname` and `port` | The whole public address, for use behind a proxy. |
| `maxsock` | `100` | Open client connections. |
| `maxinput` | `1024000` | Requests larger than this go to a temp file.  The headers must fit. |
| `maxline` | `4096` | The longest request or header line. |
| `socktimeout` | `30` | The default of the next two. |
| `recvwait`, `sendwait` | `socktimeout` | How long to wait for the client. |
| `keepwait` | `30` | How long an idle connection stays open; 0 turns keep-alive off. |
| `closewait` | `2` | How long to drain a connection that is closing. |
| `bufsize` | `16000` | The read buffer. |
| `certfile` | none | nsssl only.  PEM; relative to `home/servers/S/modules/nsssl`. |
| `keyfile` | `keyfile.pem` | nsssl only. |

Loaded in `ns/modules`, the section is `ns/module/nssock` and needs `defaultserver`.
`ns/module/nssock/servers` maps servers to host names.

### nslog

| Parameter | Default | |
|---|---|---|
| `file` | `access.log` | Relative to `home/servers/S/modules/nslog`. |
| `logcombined` | `true` | Add the referer and user agent. |
| `formattedtime` | `true` | Readable times rather than Unix ones. |
| `logreqtime` | `false` | Add the time each request took. |
| `suppressquery` | `false` | Leave the query out. |
| `extendedheaders` | none | More request headers to log, with commas between them. |
| `maxbuffer` | `0` | Lines to hold before writing. |
| `rolllog` | `true` | Roll the log every day. |
| `rollhour` | `0` | At this hour. |
| `rollonsignal` | `false` | Also roll on `SIGHUP`. |
| `rollfmt` | none | A time format for the names of rolled logs. |
| `maxbackup` | `100` | Rolled logs to keep. |

### nsperm

No settings.  It reads `passwd`, `group`, `perms`, `hosts.allow` and `hosts.deny` from
`home/servers/S/modules/nsperm` ([guide](guide.md#8-require-a-password)).

### nscgi

| Parameter | Default | |
|---|---|---|
| `map` | none | Can repeat.  `"METHOD /url /path"`, where the path is a directory or one script. |
| `limit` | `0` | Scripts running at once; 0 is no limit. |
| `maxwait` | `30` | How long to wait when at the limit. |
| `systemenvironment` | `false` | Give scripts the server's environment. |
| `interps` | none | A name `X`; `ns/interps/X` maps extensions to interpreters. |
| `environment` | none | A name `X`; `ns/environment/X` holds extra variables. |

### nsdb

`ns/db/drivers` names the drivers: `ns_param sqlite nssqlite.so`, or `ns_param external nsext.so`.
`ns/db/pools` names the pools, each with a description.  Each pool has a section `ns/db/pool/<pool>`:

| Parameter | Default | |
|---|---|---|
| `driver` | required | |
| `datasource` | required | For SQLite, the database file. |
| `connections` | `2` | Handles in the pool. |
| `user`, `password` | none | |
| `maxidle` | `600` | Close a connection that was idle this long. |
| `maxopen` | `3600` | Close a connection that was open this long. |
| `checkinterval` | `600` | How often to look for those. |
| `verbose` | `false` | Log every statement. |
| `logsqlerrors` | `false` | Log SQL errors. |

`ns/server/S/db` says what a server may use: `pools` is a list with commas, or `*`, and `defaultpool` is
the one `ns_db gethandle` takes.

### nsext

The driver for a database daemon, in `ns/db/driver/external`.  It needs `localdaemon` (a program to
start; relative to `home/bin`) or `remotehost` with `remoteport`.

| Parameter | Default | |
|---|---|---|
| `param` | none | Sent to the daemon with the datasource. |
| `timeout` | `60` | For each read and write; 0 waits for ever. |
| `trimdata` | `false` | Strip spaces from the end of values. |
| `maxelementsize` | `32768` | The largest value to accept. |
| `iotrace` | `false` | Log every message. |

### nsproxy

No settings.  Configure pools from Tcl with `ns_proxy config pool ?-flag value ...?`.  Times are in
milliseconds.

| Flag | Default | |
|---|---|---|
| `-max` | `5` | Workers in the pool. |
| `-min` | `0` | |
| `-gettimeout` | `500` | How long to wait for a free worker. |
| `-evaltimeout` | `500` | How long a script may run. |
| `-waittimeout` | `100` | How long to wait for a worker to exit. |
| `-init`, `-reinit` | none | Scripts for a new worker, and for one that is reused. |
| `-exec` | `nsproxy`, next to `nsd` | The worker program. |

### nscp

| Parameter | Default | |
|---|---|---|
| `address`, `port` | required | Where to listen.  Use `127.0.0.1`. |
| `echopassword` | `true` | `false` hides the password as it is typed. |
| `cpcmdlogging` | `false` | Log every command. |

`ns/server/S/module/nscp/users` has a line `ns_param user "name:hash"` for each user.

### nszlib

No settings.  It adds `ns_zlib` and makes the `gzip` settings work.

## Limits set from Tcl

Call these from a file in `home/servers/S/modules/tcl`.

| `ns_limits set <name>` | Default | |
|---|---|---|
| `-maxrun` | `100` | Requests running. |
| `-maxwait` | `100` | Requests waiting; the rest get a 503. |
| `-maxupload` | `10240000` | Body size; larger ones get a 413. |
| `-timeout` | `60` | How long a request may wait. |

`ns_limits register <name> <server> <method> <url>` applies them to part of a site, and
`ns_pools register` does the same for a thread pool.  The name `default` covers everything else.

## Accepted but not used

A socket driver reads `maxheader` and does nothing with it, as in AOLserver 4.5.  Use `maxinput`.
