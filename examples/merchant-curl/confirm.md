# Confirm

Every outcome was observed against a WireMock stub, never a real rail. The worker settles the charge ([reconciler](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/reconciler.md)), so poll `GET /v1/payment_intents/{id}` or take the webhook.

## Push rail (MTN)

```bash
vpay-call POST /payment_intents/pi_xxx/confirm \
  --key order_1234_confirm_1 \
  --data 'payment_method_data[type]=mtn_momo&payment_method_data[mtn_momo][msisdn]=237670000000'
```

The answer is `"status": "processing"`, `"next_action": null`, and the payer gets a prompt. **Do not ship on `processing`.**

The intent's `currency` must be the rail's. The shipped config puts `mtn_momo` on `EUR`, so an XAF intent is a `400` naming `payment_method_data[type]`.

## Redirect rail (Orange)

```bash
vpay-call POST /payment_intents/pi_xxx/confirm \
  --key order_1234_confirm_1 \
  --data 'payment_method_data[type]=orange_money&return_url=https://shop.example/order/1234/return'
```

The answer is `requires_action` with `next_action.redirect_to_url.url`. Send the payer's browser there; `return_url` comes
back as sent.

`GET /v1/payment_intents/{id}` returns the same `next_action`, so a lost response strands nothing ([crash-safety](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/crash-safety.md)).

A `return_url` that is missing, not `http`/`https`, or over 2048 characters is a `400` naming `return_url`.

See [the other answers](confirm-errors.md). Back to [raw HTTP](README.md).
