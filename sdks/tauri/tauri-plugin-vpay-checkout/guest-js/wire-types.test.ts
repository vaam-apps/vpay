import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import type {
  Input,
  InputView,
  ListRow,
  Outcome,
  Screen,
  Trailing,
} from "./generated/wire-types.js";

/**
 * The generated TypeScript types against the pages the Rust core really emits
 * (`core/tests/screens/*.json`, which `core/tests/screens.rs` keeps equal to
 * the Rust output). `tsc` checks every field this file reads against the
 * generated type; the assertions check the value is there at run time.
 */
const SCREENS = join(import.meta.dirname, "..", "core", "tests", "screens");

function load(name: string): Screen {
  return JSON.parse(readFileSync(join(SCREENS, name), "utf8")) as Screen;
}

/** Reads a different field of every page kind, and fails to compile when a kind is missing. */
function title(screen: Screen): string {
  switch (screen.kind) {
    case "loading":
    case "confirming":
      return screen.text;
    case "chooseMethod":
    case "field":
    case "country":
    case "review":
    case "waiting":
    case "bankCheck":
    case "done":
      return screen.title;
    default: {
      const unreachable: never = screen;
      return unreachable;
    }
  }
}

function trailingKind(row: ListRow): Trailing["kind"] {
  return row.trailing.kind;
}

function inputStyle(input: InputView): InputView["style"] {
  return input.style;
}

describe("the generated wire types decode the core's pages", () => {
  const files = readdirSync(SCREENS).filter((f) => f.endsWith(".json"));

  it("finds the committed pages", () => {
    expect(files.length).toBeGreaterThanOrEqual(19);
  });

  it.each(files)("%s has the generated shape", (file) => {
    const raw = JSON.parse(readFileSync(join(SCREENS, file), "utf8")) as Record<
      string,
      unknown
    >;
    const screen = load(file);

    expect(screen.kind).toBe(raw["kind"]);
    expect(title(screen)).toBe(raw["title"] ?? raw["text"]);
  });

  it("reads a field page down to its input style and a done page down to its rows", () => {
    const field = load("Number.json");
    if (field.kind !== "field") {
      throw new Error("Number.json is a field page");
    }
    expect(inputStyle(field.field.input)).toBe("phone");
    expect(field.field.maxLen).toBeGreaterThan(0);
    expect(field.method.kind).toBe("mobile_money");

    const done = load("Paid.json");
    if (done.kind !== "done") {
      throw new Error("Paid.json is a done page");
    }
    expect(done.status).toBe("succeeded");
    expect(done.isFinal).toBe(true);
    expect(done.rows.map(trailingKind)).toEqual(["none", "none"]);

    const review = load("Review.json");
    if (review.kind !== "review") {
      throw new Error("Review.json is a review page");
    }
    expect(review.rows.map(trailingKind)).toContain("change");
  });

  it("types the taps the sheet sends and the outcomes the core returns", () => {
    const tap: Input = { kind: "selectMethod", code: "mtn_momo" };
    const close: Input = { kind: "close" };
    const dismissed: Outcome = {
      kind: "dismissed",
      sessionId: "cs_1",
      paymentIntentId: "pi_1",
      confirmSent: true,
      stage: "waiting",
    };
    const useInApp: Outcome = { kind: "useInApp" };

    expect(JSON.stringify(tap)).toBe(
      '{"kind":"selectMethod","code":"mtn_momo"}',
    );
    expect(close.kind).toBe("close");
    expect(dismissed.kind).toBe("dismissed");
    expect(useInApp.kind).toBe("useInApp");
  });
});
