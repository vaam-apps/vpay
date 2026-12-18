# Why it reaches `succeeded`

`processing` is a push rail's success state at confirm. The `vpay-worker` container (not optional) claims the `poll_charge`
job the confirm committed with the charge, asks the MTN WireMock host whether the payer approved, and settles the charge in
one transaction. The first poll is immediate; `vpay_worker::poll_delay`'s ladder (10 s, 20 s, 30 s, …) governs re-polls.

The example only watches, through `paymentIntents.retrieve`, because that is all a merchant can see. It fails rather than
hangs if the window closes with the intent still `processing`, usually because `vpay-worker` is not running. MTN has never
been called by this code and no money moved.

Back to the [example](../README.md).
