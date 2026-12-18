# @vaam-apps/vpay-sdk

The Node.js merchant SDK for vpay's `/v1` API. Every call is a COSE_Sign1
message signed with your Ed25519 key, every answer is opened under vpay's
pinned response keys, and the signing is **the Rust SDK's own**, compiled to
WebAssembly (`sdks/rust/wasm`) — see "How a call is signed" below. The wire
contract is [`docs/flows/signed-transport.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/signed-transport.md);
the resource calls, the form-encoded bodies and outbound-webhook verification
are as documented in [`docs/flows/merchant-auth.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/merchant-auth.md).

## Install

Inside this workspace (needs Rust, the `wasm32-unknown-unknown` target and
`wasm-bindgen-cli` at the version `Cargo.lock` pins — `cargo xtask wasm-build` says
which to install if it is missing):

```bash
pnpm --filter @vaam-apps/vpay-sdk build
```

From the registry (the published package ships the compiled `.wasm`; nothing to
build):

```bash
pnpm add @vaam-apps/vpay-sdk
```

Requires Node.js `>=22.11.0`.

## How a call is signed

`/v1` accepts no API key, and this SDK sends no token: it only seals
([ADR-0035](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0035-v1-is-a-signed-message-not-a-token.md)). A
deployment whose `auth.methods` also permits `machine_tokens` accepts a bearer
token from other callers beside a signed request
([ADR-0037](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0037-authentication-methods-are-deployment-configuration.md));
this SDK does not speak that half.
A merchant is a registered **Ed25519 public key** (`merchant_clients[].cose_keys`
in vpay's configuration); vpay finds you by the key that signed. Concretely:

1. **Seal.** For each call the SDK builds a COSE_Sign1 message over the
   payload and binds the audience, method, route template, path parameters,
   canonical query, the operation's contract digest, the payload type and the
   `Idempotency-Key`. The message **is the request body** — even for a `GET`.
2. **Send.** On `node:http`/`node:https`, because `fetch` refuses a body on
   `GET`. One attempt: a signed request is never retried by the SDK.
3. **Open.** The answer is a COSE_Sign1 message too. The SDK verifies it under
   `serverKeys.current` or `serverKeys.next`, and against _this_ request and
   status, before it reads a byte of JSON. An answer that is not sealed at all
   (vpay's coarse `401`, a proxy's error page) is `VpayUnsignedResponseError`;
   one that claims to be and does not verify is `VpayUnverifiedResponseError`.

There is no token to cache and no re-authentication. The sealing is not
reimplemented in TypeScript: `wasm/` is `sdks/rust/wasm` built with
`wasm-bindgen --target nodejs`, i.e. the same code path `vpay-sdk` (Rust) runs.
Your private key either goes in as a seed (the module signs) or **stays in
Node** behind a `crypto.KeyObject` or a `signer` callback, in which case the
module only ever sees the bytes to sign.

## Usage

```ts
import { readFileSync } from "node:fs";
import { VpayClient } from "@vaam-apps/vpay-sdk";

const vpay = new VpayClient({
  baseUrl: "https://api.vpay.example",
  clientId: "merchant_a", // kept for logs; vpay finds you by your key
  // Your Ed25519 seed (32 bytes, unpadded base64url — `cargo xtask
  // gen-envelope-key` writes it), a PKCS#8 PEM or a crypto.KeyObject.
  privateKey: readFileSync("./merchant_a.seed", "utf8"),
  // The two response keys vpay publishes (it logs them at boot): the one it
  // signs with now and the one it will after the next rotation.
  serverKeys: {
    current: readFileSync("./vpay-current.pub", "utf8").trim(),
    next: readFileSync("./vpay-next.pub", "utf8").trim(),
  },
});

const intent = await vpay.paymentIntents.create(
  {
    amount: 5000, // 5,000 FCFA — XAF is zero-decimal, see docs/flows/money.md
    currency: "xaf",
    payment_method_types: ["mtn_momo"],
    metadata: { order_id: "1234" },
  },
  { idempotencyKey: "order_1234_attempt_1" },
);

console.log(intent.id, intent.status); // pi_..., "requires_payment_method"

const confirmed = await vpay.paymentIntents.confirm(intent.id, {
  payment_method_data: {
    type: "mtn_momo",
    mtn_momo: { msisdn: "237670000000" },
  },
});

// `processing` means NOT YET. Wait for a payment_intent.succeeded webhook,
// or poll retrieve(). There is no `failed` status — see payment-lifecycle.md.
console.log(confirmed.status);

// Orange Money is a redirect rail:
const redirectConfirm = await vpay.paymentIntents.confirm(intent.id, {
  payment_method_data: { type: "orange_money" },
  return_url: "https://shop.example/return",
});
if (redirectConfirm.next_action?.type === "redirect_to_url") {
  // redirect the payer's browser to redirectConfirm.next_action.redirect_to_url.url
}

await vpay.paymentIntents.retrieve(intent.id);
await vpay.paymentIntents.cancel(intent.id);
await vpay.paymentIntents.list({ limit: 10 });

await vpay.refunds.create({
  payment_intent: intent.id,
  reason: "requested_by_customer",
});
await vpay.events.list({ type: "payment_intent.succeeded", limit: 20 });
// vpay.balance.retrieve() is in the surface but no route serves it: it is
// refused locally (VpayInvalidParamsError) before anything is signed.

// Checkout Sessions (Step 9). A session references an intent you already
// created; it never creates one, and it carries where the payer goes next.
const hosted = await vpay.checkout.sessions.create({
  payment_intent: intent.id,
  ui_mode: "hosted",
  // vpay substitutes {CHECKOUT_SESSION_ID} when it forwards the payer, and
  // appends nothing else. Omit it and the return has no correlation.
  success_url: "https://shop.example/ok?sid={CHECKOUT_SESSION_ID}",
  cancel_url: "https://shop.example/cancel",
});
// Send the payer to hosted.url — the session secret is in its fragment.

const embedded = await vpay.checkout.sessions.create({
  payment_intent: intent.id,
  ui_mode: "embedded",
  return_url: "https://shop.example/order/42",
});
// Hand embedded.client_secret to @vaam-apps/vpay-stripe-js's initEmbeddedCheckout.

await vpay.checkout.sessions.retrieve(hosted.id);
await vpay.checkout.sessions.list({ payment_intent: intent.id, limit: 10 });
await vpay.checkout.sessions.expire(hosted.id); // open -> expired
```

`create()` and `retrieve()` responses carry a `client_secret` (`intent.client_secret`,
typed `string | undefined`) — the payer credential `/v1/browser` accepts for a
browser-side confirm. Hand it straight to `@vaam-apps/vpay-stripe-js` on the page you
render for the payer; never log it or send it anywhere but the browser. It is
the one field on `PaymentIntent` that is genuinely absent — not `null` — from
every other response shape: a `list()` item and `event.data.object` never
carry it, so a merchant's own listing view or a stored/forwarded webhook body
never receives a live payer credential for intents it did not just create.

A Checkout Session's own `client_secret` (`cs_…_secret_…`) is a **different**
credential from the intent's: it authorises reading that session, never
confirming the intent. Like the intent's, it is present on `create()` and
`retrieve()` only and absent from every `list()` item. Unlike the intent's, it
does not print: every `CheckoutSession` this SDK returns redacts it — and the
fragment of a hosted session's `url`, which holds the same value — from
`util.inspect`, so `console.log(session)` cannot leak it. `JSON.stringify` is
left faithful, because an embedded integration has to serialise the secret to
get it to the browser at all.

## Configuration

| Option       | Default          | Notes                                                                                                                                                                                                                                                                                                                                         |
| ------------ | ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `baseUrl`    | —                | Required, e.g. `https://api.vpay.example`.                                                                                                                                                                                                                                                                                                    |
| `clientId`   | —                | Required. Your registered `client_id`. Not sent: vpay resolves the merchant from the signing key.                                                                                                                                                                                                                                             |
| `privateKey` | —                | Exactly one of this and `signer`. An Ed25519 key as the 32-byte seed (bytes, or unpadded base64url text), PKCS#8 PEM text, or a `crypto.KeyObject`. An RSA or P-256 key is a `VpayConfigError` at construction. Never logged, never serialized.                                                                                               |
| `signer`     | —                | `{ publicKey, sign(tbs) }` for a key this process cannot read (a KMS, an HSM). `sign` receives the exact bytes to sign and returns the 64-byte pure-Ed25519 signature (`crypto.sign(null, tbs, key)`). A signature that does not verify under `publicKey` is refused before it is sent, with the cause, instead of becoming the coarse `401`. |
| `serverKeys` | —                | Required. `{ current, next? }`, each 32 bytes (bytes or unpadded base64url). An answer sealed by any other key is refused (`VpayUnverifiedResponseError`). Pin `next` before vpay rotates so a rotation is not a flag day.                                                                                                                    |
| `audience`   | `baseUrl`        | What every signature is addressed to: vpay's `deployment.public_base_url`. Set it when your server reaches vpay by a different URL than payers do — see below.                                                                                                                                                                                |
| `timeoutMs`  | `30000`          | Applies to every resource call.                                                                                                                                                                                                                                                                                                               |
| `agent`      | the global agent | An `http.Agent`/`https.Agent` for a proxy or a pool. (There is no `fetch` option: a sealed `GET` has a body.)                                                                                                                                                                                                                                 |

### Reaching vpay by an internal URL

Two things look like one and are not:

- **`baseUrl`** — where this process sends the HTTP request. It has to be
  reachable from _your_ server: a compose service name, a private DNS name, a
  service-mesh address.
- **`audience`** — what vpay calls _itself_. The signature binds
  `deployment.public_base_url` as the server was configured with it, and a
  server compares the string byte for byte. The URL you happened to POST to is
  never consulted.

They coincide for a merchant on the public internet, which is why `audience`
defaults to `baseUrl`. They do not coincide the moment your server reaches
vpay by an internal name, and then every request is vpay's coarse unsigned
`401` — the key, the signature and the `client_id` are all correct and the
response says nothing about audiences.

```ts
// The demo stack: the shop's container reaches vpay at the compose service
// name, but vpay's `deployment.public_base_url` is the published host port.
const vpay = new VpayClient({
  baseUrl: "http://vpay-server:8080",
  audience: "http://localhost:8080",
  clientId: "shop-merchant",
  privateKey,
  serverKeys,
});
```

## Error handling

Every error extends `VpayError`, so `catch (err) { if (err instanceof VpayError) ... }`
works as a catch-all; narrow further with `instanceof` on a specific subclass:

| Class                         | When                                                                                                                                                                                                                                                                                                            | Fields                                       |
| ----------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------- |
| `VpayApiError`                | A non-2xx response from a `/v1` resource route.                                                                                                                                                                                                                                                                 | `status`, `type`, `code`, `message`, `param` |
| `VpayUnsignedResponseError`   | vpay refused the call before it was handled: the answer is not sealed (an unregistered or disabled key, a replayed message, the wrong audience — all the same bytes by design — or a proxy's error page). Never retried.                                                                                        | `status`                                     |
| `VpayUnverifiedResponseError` | The answer claims to be sealed and does not verify under `serverKeys` (a stale pin after a rotation, or the wrong deployment).                                                                                                                                                                                  | —                                            |
| `VpayUnexpectedResponseError` | A verified answer that isn't the shape this SDK expects — an empty body, or JSON that is not the Stripe-shaped error envelope on a non-2xx status.                                                                                                                                                              | `status`, `bodyPrefix` (first 500 bytes)     |
| `VpayTransportError`          | DNS, TLS, connection refused, timeout (the cause is a `TimeoutError` when the timeout fired).                                                                                                                                                                                                                   | `cause` (the underlying error)               |
| `VpayConfigError`             | The SDK was misconfigured — caught at construction where possible.                                                                                                                                                                                                                                              | —                                            |
| `VpayInvalidParamsError`      | A request parameter this SDK refuses to send, caught before anything is sent: an amount outside `0..=2^53-1`, a value the form encoder cannot put on the wire exactly (a non-safe-integer number, a `Date`, a `Map`), an empty or all-dots path `id`, a URL beside `outOfBand`. Not a `TypeError` (2026-10-21). | `param`, `message`                           |
| `WebhookSignatureError`       | `verifyWebhook` rejected a signature.                                                                                                                                                                                                                                                                           | —                                            |

```ts
import {
  VpayApiError,
  VpayError,
  VpayUnsignedResponseError,
} from "@vaam-apps/vpay-sdk";

try {
  await vpay.paymentIntents.create({
    amount: 5000,
    currency: "xaf",
    payment_method_types: ["mtn_momo"],
  });
} catch (err) {
  if (err instanceof VpayApiError) {
    console.error(err.status, err.type, err.code, err.message, err.param);
  } else if (err instanceof VpayUnsignedResponseError) {
    console.error("vpay refused the signature:", err.status);
  } else if (err instanceof VpayError) {
    console.error(err.name, err.message);
  }
}
```

`VpayApiError` is one class for every error envelope: the envelope's `type`
is a _field_, not a subclass. Branch on `code`, which is what the server
treats as the machine-readable answer — two idempotency errors share a status
(`400`) and a `type` (`idempotency_error`) and mean opposite things:

```ts
if (err instanceof VpayApiError) {
  if (err.code === "idempotency_key_in_flight") {
    // The first request under this key has not finished. Wait, then send
    // the same call again — do not mint a new key.
  } else if (err.code === "idempotency_key_in_use") {
    // The key was already used with a different body. Retrying cannot help.
  }
}
```

## Webhook verification

```ts
import { createServer } from "node:http";
import { verifyWebhook, WebhookSignatureError } from "@vaam-apps/vpay-sdk";

// Read the secret once, at startup, so a misconfigured deployment fails
// loudly instead of rejecting every delivery as a bad signature. Under
// `noUncheckedIndexedAccess` this is `string | undefined` until you narrow it.
const webhookSecret = process.env["VPAY_WEBHOOK_SECRET"];
if (webhookSecret === undefined) {
  throw new Error("VPAY_WEBHOOK_SECRET is not set");
}

createServer((req, res) => {
  let raw = "";
  req.on("data", (chunk: Buffer) => (raw += chunk.toString("utf8")));
  req.on("end", () => {
    // `IncomingHttpHeaders` types every header as `string | string[]`, because
    // a header may legitimately be repeated. A repeated `Vpay-Signature` is
    // not something vpay sends, and joining or picking one arbitrarily would
    // verify against bytes nobody promised — so reject it.
    const header = req.headers["vpay-signature"];
    if (typeof header !== "string") {
      res.writeHead(400).end("missing or repeated Vpay-Signature");
      return;
    }

    let event;
    try {
      // The RAW request body must be used — parsing and re-stringifying it
      // breaks the HMAC. Do not run a body-parsing middleware before this.
      event = verifyWebhook({
        rawBody: raw,
        signatureHeader: header,
        secret: webhookSecret,
      });
    } catch (err) {
      if (err instanceof WebhookSignatureError) {
        res.writeHead(400).end("bad signature");
        return;
      }
      throw err;
    }

    // Delivery is at-least-once. verifyWebhook does not dedupe by event.id —
    // that is your job. Keep a set (or a unique DB constraint) of processed
    // event.id values and skip anything you've already handled.
    console.log("event", event.id, event.type);
    res.writeHead(200).end("ok");
  });
}).listen(4242);
```

## `scripts/vpay-call.mjs`

One signed `/v1` call from a shell — what `curl` cannot do, because the request
is a COSE message and not a header on an ordinary one. The path is under `/v1`;
the verified JSON goes to stdout, the HTTP status to stderr, and the exit code is
0 for a 2xx:

```bash
pnpm --filter @vaam-apps/vpay-sdk build
export VPAY_BASE_URL=http://localhost:8080
export VPAY_MERCHANT_SIGNING_SEED_PATH=.e2e/demo-merchant/signing.seed
export VPAY_SERVER_KEY_CURRENT_PATH=.e2e/envelope/current.pub
node sdks/nodejs/scripts/vpay-call.mjs GET /payment_intents --query 'limit=3'
node sdks/nodejs/scripts/vpay-call.mjs POST /payment_intents \
  --data 'amount=5000&currency=xaf&payment_method_types[0]=mtn_momo' --key order-42
```

## More

The guide for people is at
[vpay-oss.vaam.store](https://vpay-oss.vaam.store). What each SDK supports is
in [docs/sdks/parity.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/sdks/parity.md).
