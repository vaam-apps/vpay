#!/usr/bin/env node
/**
 * Mints a PaymentIntent with `@vaam-apps/vpay-sdk` and prints a URL that opens this
 * example ready to confirm it — the "server" half of the integration this
 * package's own README (`../../sdks/stripe-js/README.md`) describes:
 *
 *   const intent = await vpay.paymentIntents.create({...});
 *   res.render("checkout", { publishableKey, clientSecret: intent.client_secret });
 *
 * Deliberately plain JavaScript, not TypeScript — same reason
 * `examples/merchant-node/index.mjs` is plain JS: no build step for a
 * standalone example. `@vaam-apps/vpay-sdk`'s `PaymentIntent` type
 * (`sdks/nodejs/src/types.ts`) now declares `client_secret?: string`,
 * matching the server's `create`/`retrieve` responses since migration
 * `0026` (`vpay_api::model::PaymentIntentWithSecret`, decision D2) — so
 * `intent.client_secret` below is typed, not a cast, for a TypeScript
 * caller too. It is absent (`undefined`), not `null`, on a `list()` item
 * or `event.data.object`, which never carry it.
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { VpayClient, VpayError } from "@vaam-apps/vpay-sdk";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = join(here, "..", "..");

const baseUrl = process.env.VPAY_BASE_URL ?? "http://localhost:8080";
// `shop-merchant` since 2026-09-11 (exp51), and the twin of
// `frontends/tests/e2e/cypress/tasks/checkoutTasks.ts`: the demo dashboard
// reads exactly one tenant (`demo_dashboard_merchant`, the shop's), so an
// intent minted as `demo-merchant` is one the dashboard cannot show and whose
// by-id read is the uniform cross-tenant 404. Override the three variables
// below to mint as the other merchant.
const clientId = process.env.VPAY_MERCHANT_CLIENT_ID ?? "shop-merchant";
const seedPath =
  process.env.VPAY_MERCHANT_SIGNING_SEED_PATH ??
  join(repoRoot, ".e2e", "shop-merchant", "signing.seed");
const serverKeyCurrentPath =
  process.env.VPAY_SERVER_KEY_CURRENT_PATH ??
  join(repoRoot, ".e2e", "envelope", "current.pub");
const serverKeyNextPath =
  process.env.VPAY_SERVER_KEY_NEXT_PATH ??
  join(repoRoot, ".e2e", "envelope", "next.pub");
// Fixed, not read off the config file: `cargo xtask gen-demo-keys` writes this
// exact literal into `.e2e/application-demo.yml` (see that recipe's
// comment on why it is fixed rather than generated), and this script exists
// for the same demo stack that overlay registers.
const publishableKey =
  process.env.CHECKOUT_PUBLISHABLE_KEY ?? "pk_test_shopmerchantsandbox1";
const checkoutPort = process.env.CHECKOUT_BROWSER_PORT ?? "4180";
// The rail's settlement currency. Defaults to XAF, the demo stack's; the
// `live` profile (MTN's real sandbox) settles `mtn_momo` in EUR, which is why
// docs/runbooks/live-sandbox-test.md sets MINT_CURRENCY=eur (docs/flows/money.md).
const currency = process.env.MINT_CURRENCY ?? "xaf";

function readKey(path, what) {
  try {
    return readFileSync(path, "utf8").trim();
  } catch (cause) {
    console.error(
      `checkout-browser/mint: cannot read ${what} at ${path}.\n` +
        `Run \`cargo xtask gen-demo-keys\` first (or \`cargo xtask demo\`, which does it for you), or point\n` +
        `VPAY_MERCHANT_SIGNING_SEED_PATH, VPAY_SERVER_KEY_CURRENT_PATH and\n` +
        `VPAY_SERVER_KEY_NEXT_PATH at a different merchant's keys.`,
    );
    process.exitCode = 1;
    throw cause;
  }
}

const vpay = new VpayClient({
  baseUrl,
  clientId,
  privateKey: readKey(seedPath, "the merchant signing seed"),
  serverKeys: {
    current: readKey(serverKeyCurrentPath, "vpay's current response key"),
    next: readKey(serverKeyNextPath, "vpay's next response key"),
  },
});

async function main() {
  const idempotencyKey = `checkout-browser-mint-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  const intent = await vpay.paymentIntents.create(
    {
      // 5 000 FCFA — XAF is zero-decimal, so this is the integer 5000 on the
      // wire. It has to match the rail THIS DEMO STACK configures, which
      // since 2026-09-04 (Step 9, lane 4) is XAF on both rails: the overlay
      // `cargo xtask gen-demo-keys` writes now carries its own `providers:` block.
      // `config/application.yml` still settles `mtn_momo` in EUR, because
      // MTN's real sandbox rejects XAF (`docs/flows/money.md`) — do not read
      // this line as a statement about the sandbox.
      //
      // A disagreement here is a real refusal on confirm and not a silent
      // mismatch: `invalid_request_error/invalid_request: rail 'mtn_momo'
      // settles in <x>; this PaymentIntent is <y>`.
      amount: 5000,
      currency,
      payment_method_types: ["mtn_momo"],
      metadata: { source: "examples/checkout-browser" },
    },
    { idempotencyKey },
  );

  const clientSecret = intent.client_secret;
  if (typeof clientSecret !== "string" || clientSecret.length === 0) {
    throw new Error(
      "checkout-browser/mint: the create() response has no client_secret. Either the server " +
        "does not implement Step 5c's PaymentIntentWithSecret, or this is a list/event " +
        "payload rather than a create()/retrieve() response (see this file's header comment).",
    );
  }

  const url = new URL(`http://localhost:${checkoutPort}/`);
  url.searchParams.set("pk", publishableKey);
  url.searchParams.set("client_secret", clientSecret);
  url.searchParams.set("api", baseUrl);

  console.log(`created ${intent.id} (${intent.status})`);
  console.log();
  console.log("open this in a browser:");
  console.log(`  ${url.toString()}`);
}

main().catch((err) => {
  if (err instanceof VpayError) {
    console.error(`${err.name}: ${err.message}`);
  } else {
    console.error("failed:", err);
  }
  process.exitCode = 1;
});
