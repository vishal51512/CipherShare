# Components and API

```mermaid
flowchart LR
  UI[Flutter] --> FRB[flutter_rust_bridge]
  FRB --> API[api::request]
  API --> Job
  CLI[Clap CLI] --> Job
  CLI --> Package[age packages]
  Job --> Profile
  Profile --> SQLite[(Trust and history)]
  Profile --> Store[System credentials]
  Job --> Transfer[Streaming and verification]
  Transfer --> Disk[Private staging and files]
  Job --> Session[Quinn and rustls]
  Session <--> Peer[Paired endpoint]
  Session <-->|Optional| Relay[UDP forwarder]
  Relay <--> Peer
```

## Rust

Run `cargo doc --locked --no-deps` to generate the reference. The public
entry points are `Profile::open`, `Profile::pair`, `Job::run`,
`network::discover`, `relay::serve` and `package::package`. Create a
profile on the worker thread. Each job holds one peer fingerprint and
socket address. An output directory selects receive mode. A control
object owns pause and cancel flags. The synchronous report callback
receives current file position, file size and average newly streamed
bytes per second. Callbacks must return promptly.

## Flutter

The generated Dart request function takes a JSON string and returns a
future containing JSON. Calls are local to the process. The bridge has
no socket listener. Errors produce an object with an error field. Only
one background job is allowed. A new process has no active job.

| Operation | Extra input | Result |
| --- | --- | --- |
| snapshot | none | id, public code, peer IDs and recent history |
| pair | id, code | updated snapshot |
| forget | id | updated snapshot |
| clear | none | snapshot without history |
| discover | none | list of unverified socket addresses |
| start | job | null after starting a worker |
| pause, resume, cancel | none | null |
| status | none | null before first job, otherwise active and optional pos, size, speed, bytes or error |

A send request looks like this. Replace the placeholder with a paired ID.

```json
{"op":"start","job":{"peer":"PAIRED_ID","address":"192.168.1.8:45454","paths":["./notes"],"output":null,"visible":false}}
```

For receive, set output to a directory, paths to an empty array, and
address to a local bind address. Poll status until active becomes false.
After editing the Rust API, install version 2.11.1 of
`flutter_rust_bridge_codegen` and cargo-expand, then run
`flutter_rust_bridge_codegen generate` in ui. Commit both generated sides.
