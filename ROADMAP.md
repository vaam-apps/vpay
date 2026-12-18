# Roadmap

What vpay has not built yet, and the choices its maintainers have not made. The older plans and status history are in the
maintainers' private records.

## Not built yet

Each item is a `ProviderError::NotImplemented` token that shipping code returns.
[schemas/not-implemented.md](schemas/not-implemented.md) lists them, and `verify-status` checks that list against the code.

- `orange_money::refund`: an Orange refund is an outbound transfer, and no Orange transfer API is documented here.
- `notchpay::refund`: Notch Pay's refund request carries no idempotency key, so a re-sent refund could pay twice.

## More

- [Security gaps](docs/roadmap/security-gaps.md)
- [Open decisions](docs/roadmap/open-decisions.md), and [the rest](docs/roadmap/open-decisions-more.md)
