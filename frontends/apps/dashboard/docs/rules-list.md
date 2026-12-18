# The rules this app is held to

- **No computed `className`, no raw status colour** (`cargo xtask verify-ui`, checks 7a-i to 7a-iii): a class string is a literal of 60 characters or fewer, and a status is drawn by its status system. An unknown status renders as text, not a coloured pill, because a green badge on an unfamiliar value is a claim.
- **`data-theme` is `dark`**, pinned by `src/layout.test.tsx`: `@vaam-apps/ui` registers `dark` and an opt-in `light`, and any other value renders the page unstyled with no error.
- **Absence is the honest shape.** No "Rail" column (`payment_method_types` are the rails an intent _may_ use, headed **Methods**). The detail view renders the masked payer from `charges.payer_ref_masked` (`+237••••67`) and a null one as a dash. Deriving a mask from the phone number is the trade this refuses.
- **Only the generated client's types may be imported** (`eslint.config.js`) until VP-6b builds the signed reader.
- **One credential per request, forwarded from nowhere** (`src/server/dash-fetch.ts`).
- **No dropdown and no shadow.**

Back to the [dashboard](../README.md).
