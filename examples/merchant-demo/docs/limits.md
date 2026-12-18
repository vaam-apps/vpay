# Currencies and limits

MTN intents are **EUR** and Orange intents **XAF**: `config/application.yml` puts `mtn_momo` on EUR (MTN's sandbox rejects
XAF) and `orange_money` on XAF, and `/v1` refuses a confirm whose intent currency is not the rail's. That is a config
value, never a code branch (ADR-0003).

## What the demo cannot show

- **`amount_received`.** Settlement writes it, but the `payment_intent` object does not carry it, so a merchant client cannot see it. Printing it would mean reading the database behind the API.
- **A payer visiting Orange's hosted page.** Outcome 4 prints the URL, and the stub answers as though the payer completed it. Nothing opens the URL.
- **A rail calling us.** Every settlement came from vpay asking, not being told. The demo prints that sentence under the table; no assertion backs it.

Back to the [demo](../README.md).
