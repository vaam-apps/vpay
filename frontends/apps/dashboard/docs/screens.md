# How the screens are built

posted until the last answer. It needs JavaScript; that is the cost.

**Every choice is a bottom sheet** (`@vaam-apps/ui`'s `MoreDetailDrawer`). `src/no-dropdowns.test.ts` fails on a `<select>`,
`aria-haspopup`, a menu, listbox or combobox role, or a popup component. **No shadows** (`src/no-shadows.test.ts`): never
`variant="elevated"`, never `shadow-*`.

Back to the [dashboard](../README.md).
