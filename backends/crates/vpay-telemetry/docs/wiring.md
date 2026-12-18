# Wiring, layout, dependencies and tests

```rust
let guard = vpay_telemetry::start(&settings)?;                       // builds the providers; installs nothing
metrics::set_global_recorder(guard.recorder(prometheus_recorder))?;  // the fan-out
let layers = guard.layer();                                          // None when no signal is on
// add `layers` beside the console layer, each with its own filter, never under a global one
guard.shutdown(Duration::from_secs(5)).await;                        // on every way out
```

`vpay-server`'s `install_process_defaults` is the one caller. An absent layer is **not** added as `None`: a `None` layer has
no filter and would make every callsite of every crate interesting to the registry.

See [layout, dependencies and tests](layout.md). Back to the [crate](../README.md).
