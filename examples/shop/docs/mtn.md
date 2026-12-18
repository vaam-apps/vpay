# MTN MoMo test numbers

#### MTN MoMo (`mtn_momo`)

Typed on **vpay's** checkout page: MTN is a push rail, so vpay prompts the handset.

| Number         | What happens                      | Order    | vpay code              | The rail said                   |
| -------------- | --------------------------------- | -------- | ---------------------- | ------------------------------- |
| `237670000000` | Pays; so does any unlisted number | `paid`   | —                      | `SUCCESSFUL`                    |
| `237670000101` | Too little money                  | `failed` | `insufficient_funds`   | `NOT_ENOUGH_FUNDS`              |
| `237670000102` | Prompt expires                    | `failed` | `payer_timeout`        | `COULD_NOT_PERFORM_TRANSACTION` |
| `237670000103` | Payer refuses                     | `failed` | `payer_declined`       | `PAYMENT_NOT_APPROVED`          |
| `237670000400` | Refused at submit                 | `failed` | `invalid_payer`        | `PAYER_NOT_FOUND (HTTP 400)`    |
| `237670000503` | Rail unavailable                  | `failed` | `provider_unavailable` | `SERVICE_UNAVAILABLE`           |

See [notes](mtn-notes.md). Back to the [test numbers](test-numbers.md).
