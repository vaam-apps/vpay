# What you cannot customise

- **The phone field's country.** The rail spec declares one `region` per field (`"CM"` for MTN Cameroon) and the server enforces it. A picker needs the spec to carry `regions` as a list first, a backend change.
- **Your own form fields.** The server declares the field set so the sheet can render a rail it has never heard of, and a merchant-injected field would collect data vpay cannot validate (and, with cards, raise a PCI question). Put your input in your own UI before the sheet, or in the intent's `metadata`.

Back to [customising](customise.md).
