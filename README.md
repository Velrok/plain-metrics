# plain metrics

A metrics server process that allows the collection of float only metrics in the form of:

```rust
(ts: Timestamp, name: String, value: f64)
```

Cli

```bash
metrics server --data-dir <path> [--socket <path>] [--http-port <port>] # start the server in the foreground
metrics record [--socket <path>] <name>=<value>[@<unix ts in seconds>]... # send one or more metrics to the server
```

Metrics are written to one TSV file per hour (UTC): `<data-dir>/YYYY/MM/DD/YYYY-MM-DDTHHZ.tsv`.
The server deletes files once their data is over a year old, including records sent with an older timestamp.
