/**
 * The IndexedDB half of {@link PageMemory}.
 *
 * IndexedDB rather than `localStorage` for one reason that matters and one
 * that will: it is the store a browser treats as evictable data rather than
 * as a synchronous main-thread API, and it is the store this page would keep
 * a recalled credential in if the maintainer ever adds a field to recall one
 * into (`memory.ts` says why there is none today).
 *
 * The whole surface is one database, one object store and one key, and
 * `idb-keyval` does the IndexedDB work: opening, creating the store, the
 * transactions.
 *
 * **Every operation resolves.** A refused `open` (a private window, storage
 * disabled, a quota), a store that is not there, a transaction that aborts —
 * each answers `null`/`undefined` rather than rejecting. A payer whose
 * browser will not store a phone number must still be able to pay, and a
 * rejected promise here would surface as a screen they cannot act on.
 *
 * `idb-keyval` opens `indexedDB` when the first operation runs, not when the
 * adapter is made, so a page that never reads or writes never opens a
 * database. A jsdom test, which has no IndexedDB of its own, installs
 * `src/testing/idb-stub.ts` as the global first.
 */
import { createStore, del, get, set } from "idb-keyval";

import type { PageMemory, PageMemoryRecord } from "./memory";
import { parseMemoryRecord } from "./memory";

export const MEMORY_DB_NAME = "vpay-checkout";
export const MEMORY_STORE = "page-memory";
/** One record per device. There is no per-merchant or per-session key: the number is the payer's, not the payment's. */
export const MEMORY_KEY = "last";

/**
 * The adapter.
 *
 * `now` is injected for the same reason `parseMemoryRecord` takes it: the
 * ninety-day horizon is a test, not a wait.
 */
export function indexedDbPageMemory(
  now: () => number = () => Date.now(),
): PageMemory {
  const store = createStore(MEMORY_DB_NAME, MEMORY_STORE);
  return {
    async read(): Promise<PageMemoryRecord | null> {
      try {
        return parseMemoryRecord(await get<unknown>(MEMORY_KEY, store), now());
      } catch {
        return null;
      }
    },
    async write(record: PageMemoryRecord): Promise<void> {
      try {
        // Written as a plain object literal rather than by passing `record`
        // through: whatever the caller hands over, exactly three members are
        // stored, so a field added to the type upstream cannot reach the disk
        // without someone editing this line.
        await set(
          MEMORY_KEY,
          {
            msisdn: record.msisdn,
            rail: record.rail,
            savedAt: record.savedAt,
          },
          store,
        );
      } catch {
        // Not remembering is the outcome; there is nothing to tell the payer.
      }
    },
    async clear(): Promise<void> {
      try {
        await del(MEMORY_KEY, store);
      } catch {
        // As in `write`.
      }
    },
  };
}

/**
 * The page's memory for this browser: the IndexedDB adapter, or nothing.
 *
 * `null` in a server render and in a browser without IndexedDB. The caller
 * pairs it with `NO_PAGE_MEMORY`.
 */
export function browserPageMemory(): PageMemory | null {
  if (typeof indexedDB === "undefined") {
    return null;
  }
  return indexedDbPageMemory();
}
