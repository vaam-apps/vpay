# Webhook verification

```ts
import { createServer } from "node:http";
import { verifyWebhook, WebhookSignatureError } from "@vaam-apps/vpay-sdk";

// Read the secret once at startup, so a misconfigured deployment fails loudly.
const secret = process.env["VPAY_WEBHOOK_SECRET"];
if (secret === undefined) throw new Error("VPAY_WEBHOOK_SECRET is not set");

createServer((req, res) => {
  let raw = "";
  req.on("data", (chunk: Buffer) => (raw += chunk.toString("utf8")));
  req.on("end", () => {
    // A repeated header is not something vpay sends: reject it.
    const header = req.headers["vpay-signature"];
    if (typeof header !== "string") {
      res.writeHead(400).end("missing or repeated Vpay-Signature");
      return;
    }
    try {
      const event = verifyWebhook({
        rawBody: raw,
        signatureHeader: header,
        secret,
      });
      console.log("event", event.id, event.type);
      res.writeHead(200).end("ok");
    } catch (err) {
      if (!(err instanceof WebhookSignatureError)) throw err;
      res.writeHead(400).end("bad signature");
    }
  });
}).listen(4242);
```

- Verify the **raw** body. Parsing and re-stringifying breaks the HMAC, so run no body-parsing middleware first.
- Delivery is at least once. `verifyWebhook` does not dedupe: keep a set (or a unique DB constraint) of processed `event.id`.

Back to the [SDK](../README.md).
