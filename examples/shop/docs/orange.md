# Orange Money test numbers

#### Orange Money (`orange_money`)

Typed on **the rail's own** page after vpay redirects you: Orange is a redirect rail, so vpay never sees the number.

| Number         | What happens                                     | Order    | vpay code        | The rail said |
| -------------- | ------------------------------------------------ | -------- | ---------------- | ------------- |
| `237690000000` | Pays. Any number not listed below does the same. | `paid`   | —                | `SUCCESS`     |
| `237690000102` | The payment window expires                       | `failed` | `payer_timeout`  | `EXPIRED`     |
| `237690000400` | Refused, with no reason the rail will name       | `failed` | `provider_error` | `FAILED`      |

See [the payer's window](orange-window.md) and [what the rail cannot express](orange-limits.md). Back to the [test numbers](test-numbers.md).
