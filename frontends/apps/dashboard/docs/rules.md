# What is kept, and the rules

The presentational components and pure logic survive with their tests, because nothing deleted is under them and VP-6b
will render them again:

- Payments table and detail: `src/components/payments-table.tsx`, `payment-detail.tsx`, `payments-filters.tsx`, `payments-pager.tsx`.
- Procedure lists: `procedure-list-view.tsx`, `procedure-table.tsx`, `procedure-pager.tsx`, over `src/dash/procedure-resources.ts`.
- Query and paging: `src/payments-query.ts`, `src/dash/procedure-paging.ts`.
- Words and colour: `src/format.ts` (the masked payer is a dash, never derived), `src/payment-status.ts`, `src/status-systems.ts`, from `@vpay/tokens`.
- Failure shape: `src/server/api.ts`, `src/components/read-failure.tsx`, `src/dash/failure.ts`.
- Storybook: `src/components/dashboard-screens.stories.tsx`, run through axe in Chromium by `pnpm --filter @vpay/dashboard test-storybook`.

Continued: [the rules this app is held to](rules-list.md). Back to the [dashboard](../README.md).
