# merchant-demo

The local demo `cargo xtask demo` runs. It signs every request as a registered merchant with the Rust SDK
([`sdks/rust`](../../sdks/rust/)) and makes **six payments on both rails, to every outcome each rail documents**. Each is
walked from `create` to the signed webhook its settlement produced, read from the receiver's request journal and verified
with the SDK.

```bash
cargo xtask demo            # generate keys, boot the stack, run this
cargo xtask demo-walk       # just this, against a stack that is already up
cargo xtask demo-down       # containers and volumes
```

The procedure, a real run's output and "what this proves / what it does not" are in the
[demo runbook](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/runbooks/demo.md).

`cargo run -p merchant-demo` also works against a running vpay: see [run it on its own](docs/run.md).

It exits `0` only when all six steps behave as expected, and exits non-zero naming the outcome that did not.

- [Run it on its own](docs/run.md)
- [The six steps](docs/steps.md)
- [The outcome table](docs/outcomes.md)
- [What each payment does](docs/payments.md)
- [Webhook check, currencies and limits](docs/limits.md)

Module docs in [`src/main.rs`](src/main.rs) say what each step proves, and why steps 2 and 3 use a plain HTTP client
(the SDK always signs).
