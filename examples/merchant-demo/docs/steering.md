# How the outcomes are steered

**Nothing in this program tells vpay what to do.** The rail stub (WireMock, over HTTP as a real rail,
[ADR-0006](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0006-no-mocks-in-main-processes.md)) picks the outcome from a field the merchant controls:

- **MTN, by MSISDN.** `confirm` mints the rail reference itself and MTN's status query is a bodiless `GET`, so the number on the submit is the only steerable field. A WireMock scenario carries the choice to the status query (`backends/tests/conformance/wiremock/mtn/mappings/demo-outcomes.json`).
- **Orange, by amount.** Its status call is a `POST` carrying `amount`, so the stub selects on the request, stateless (`.../orange/mappings/demo-outcomes.json`).

**The MTN half is order-sensitive.** Scenarios armed by a submit answer the next status query whatever the reference, so the
table runs strictly sequentially: each charge reaches a terminal state and has its webhook verified before the next
confirm. Do not parallelise it without re-reading the mapping files.

MTN's expiry is not spelled `EXPIRED` (that is Orange's word). MTN's reason for an unanswered prompt is
`COULD_NOT_PERFORM_TRANSACTION` (`vpay_adapter_mtn_momo::mapping::FAILURE_REASONS`). Both land on `payer_timeout`.

Back to the [outcome table](outcomes.md).
