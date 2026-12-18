# Usage

```ts
import { readFileSync } from "node:fs";
import { VpayClient } from "@vaam-apps/vpay-sdk";

const vpay = new VpayClient({
  baseUrl: "https://api.vpay.example",
  clientId: "merchant_a", // for logs; vpay finds you by your key
  privateKey: readFileSync("./merchant_a.seed", "utf8"),
  serverKeys: {
    current: readFileSync("./vpay-current.pub", "utf8").trim(),
    next: readFileSync("./vpay-next.pub", "utf8").trim(),
  },
});

const intent = await vpay.paymentIntents.create(
  {
    amount: 5000, // XAF is zero-decimal
    currency: "xaf",
    payment_method_types: ["mtn_momo"],
    metadata: { order_id: "1234" },
  },
  { idempotencyKey: "order_1234_attempt_1" },
);

const confirmed = await vpay.paymentIntents.confirm(intent.id, {
  payment_method_data: {
    type: "mtn_momo",
    mtn_momo: { msisdn: "237670000000" },
  },
});
// `processing` means NOT YET. Wait for a payment_intent.succeeded
// webhook, or poll retrieve(). There is no `failed` status.
```

Orange Money is a redirect rail: confirm with `{ type: "orange_money" }` and a `return_url`, then send the payer to
`next_action.redirect_to_url.url` when `next_action.type` is `redirect_to_url`.

Other calls: `paymentIntents.retrieve`, `cancel`, `list({ limit })`; `refunds.create({ payment_intent, reason })`;
`events.list({ type, limit })`. `balance.retrieve()` is refused locally with `VpayInvalidParamsError`, because no route serves it.

See also [checkout sessions and client secrets](checkout.md).

Back to the [SDK](../README.md).
