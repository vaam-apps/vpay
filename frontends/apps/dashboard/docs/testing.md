# Testing this app

```bash
pnpm --filter @vpay/dashboard test
pnpm --filter @vpay/dashboard typecheck
pnpm --filter @vpay/dashboard lint
pnpm --filter @vpay/dashboard build
```

`vitest.config.ts` sets `globals: false`, so Testing Library registers no cleanup; `vitest.setup.ts` calls
`afterEach(cleanup)`. Without it every render in a file accumulates in one `document.body`.

[`src/a11y.test.tsx`](../src/a11y.test.tsx) runs `axe-core`'s structural rules over the root layout around a page, every
sign-in screen (the key sheet open included) and each surviving component, error states too. It cannot check contrast,
because jsdom computes no paint; the Storybook run does.

Back to the [dashboard](../README.md).
