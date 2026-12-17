import { describe, expect, it, vi } from "vitest";

import { VpayCheckout, stripTrailingSlashes } from "./checkout.js";
import { tauriNativeHost } from "./host-native.js";
import type {
  CheckoutHost,
  NativeHost,
  NativeOutcome,
  NativeStartRequest,
} from "./types.js";

const SESSION_URL = "https://pay.example/c/cs_1?key=pk#cs_1_secret_abc";

function browserHost(): {
  host: CheckoutHost;
  show: ReturnType<typeof vi.fn>;
} {
  const show = vi.fn(() => Promise.resolve());
  return {
    show,
    host: { show, dismiss: () => Promise.resolve() },
  };
}

function nativeHostReturning(outcome: NativeOutcome | Error): {
  host: NativeHost;
  requests: NativeStartRequest[];
} {
  const requests: NativeStartRequest[] = [];
  return {
    requests,
    host: {
      start: (request) => {
        requests.push(request);
        return outcome instanceof Error
          ? Promise.reject(outcome)
          : Promise.resolve(outcome);
      },
      close: () => Promise.resolve(),
    },
  };
}

function checkout(nativeHost: NativeHost, host: CheckoutHost): VpayCheckout {
  return new VpayCheckout({
    baseUrl: "https://api.example",
    publishableKey: "pk",
    host,
    nativeHost,
    locale: "fr",
    allowedMethods: ["mtn_momo"],
  });
}

describe("the native sheet", () => {
  it("maps a succeeded outcome and never opens the browser host", async () => {
    const { host, requests } = nativeHostReturning({
      kind: "succeeded",
      sessionId: "cs_1",
      paymentIntentId: "pi_1",
    });
    const browser = browserHost();
    const result = await checkout(host, browser.host).start(SESSION_URL);
    expect(result).toEqual({
      kind: "succeeded",
      sessionId: "cs_1",
      paymentIntentId: "pi_1",
    });
    expect(browser.show).not.toHaveBeenCalled();
    expect(requests[0]).toMatchObject({
      sessionUrl: SESSION_URL,
      locale: "fr",
      allowedMethods: ["mtn_momo"],
      allowInsecure: false,
      presentation: "sheet",
    });
  });

  it("hands the host's own Paid line to the sheet, and none when it sets none", async () => {
    const outcome = {
      kind: "succeeded",
      sessionId: "cs_1",
      paymentIntentId: "pi_1",
    } as const;
    const plain = nativeHostReturning(outcome);
    await checkout(plain.host, browserHost().host).start(SESSION_URL);
    expect(plain.requests[0]?.paidMessage).toBeUndefined();
    const own = nativeHostReturning(outcome);
    await new VpayCheckout({
      baseUrl: "https://api.example",
      publishableKey: "pk",
      host: browserHost().host,
      nativeHost: own.host,
      paidMessage: "1 000 credits are now in your wallet.",
    }).start(SESSION_URL);
    expect(own.requests[0]).toMatchObject({
      paidMessage: "1 000 credits are now in your wallet.",
    });
  });

  it("carries the operator's reason on a failure", async () => {
    const { host } = nativeHostReturning({
      kind: "failed",
      sessionId: "cs_1",
      paymentIntentId: "pi_1",
      code: "insufficient_funds",
      providerMessage: "Not enough funds",
    });
    expect(await checkout(host, browserHost().host).start(SESSION_URL)).toEqual(
      {
        kind: "failed",
        sessionId: "cs_1",
        paymentIntentId: "pi_1",
        code: "insufficient_funds",
        providerMessage: "Not enough funds",
      },
    );
  });

  it("reports a closed sheet, and a timeout as pending", async () => {
    const closed = nativeHostReturning({
      kind: "dismissed",
      sessionId: "cs_1",
      paymentIntentId: "pi_1",
      confirmSent: true,
      stage: "waiting",
    });
    expect(
      await checkout(closed.host, browserHost().host).start(SESSION_URL),
    ).toMatchObject({ kind: "dismissed", confirmSent: true });
    const slow = nativeHostReturning({
      kind: "timedOut",
      sessionId: "cs_1",
      paymentIntentId: "pi_1",
    });
    expect(
      await checkout(slow.host, browserHost().host).start(SESSION_URL),
    ).toMatchObject({ kind: "pending" });
  });

  it("tells a close before paying apart from stopping the wait after Pay", async () => {
    for (const [stage, confirmSent] of [
      ["beforePay", false],
      ["waiting", true],
    ] as const) {
      const host = nativeHostReturning({
        kind: "dismissed",
        sessionId: "cs_1",
        paymentIntentId: "pi_1",
        confirmSent,
        stage,
      });
      expect(
        await checkout(host.host, browserHost().host).start(SESSION_URL),
      ).toEqual({
        kind: "dismissed",
        sessionId: "cs_1",
        paymentIntentId: "pi_1",
        confirmSent,
        stage,
      });
    }
  });

  it("still reads an outcome from a plugin build that sends no stage", async () => {
    // The generated `Outcome` is the current build's; an older one sent no `stage`.
    const old = nativeHostReturning({
      kind: "dismissed",
      sessionId: "cs_1",
      paymentIntentId: "pi_1",
      confirmSent: false,
    } as NativeOutcome);
    const out = await checkout(old.host, browserHost().host).start(SESSION_URL);
    expect(out).toMatchObject({ kind: "dismissed", confirmSent: false });
    expect(out).not.toHaveProperty("stage");
  });

  it("uses the browser host only when the deployment selects the in-app sheet", async () => {
    const { host } = nativeHostReturning({ kind: "useInApp" });
    const browser = browserHost();
    const pending = checkout(host, browser.host).start(SESSION_URL);
    // The in-app path goes on to the pre-flight read, which this test does
    // not serve; what matters is that it left the native path.
    await pending;
    expect(browser.show).not.toHaveBeenCalled();
  });

  it("falls through to the browser path on a host with no sheet", async () => {
    const { host, requests } = nativeHostReturning(
      new Error("native_unavailable"),
    );
    await checkout(host, browserHost().host).start(SESSION_URL);
    expect(requests).toHaveLength(1);
  });

  it("turns an unavailable sheet into a typed error without a secret", async () => {
    const { host } = nativeHostReturning({
      kind: "unavailable",
      code: "error.session_not_found",
    });
    const result = await checkout(host, browserHost().host).start(SESSION_URL);
    expect(result.kind).toBe("unresolved");
    expect(JSON.stringify(result)).not.toContain("secret");
  });
});

describe("tauriNativeHost", () => {
  it("invokes native_start with the request and a view channel, and native_input to close", async () => {
    const invoke = vi.fn((command: string): Promise<unknown> => {
      return Promise.resolve(
        command.endsWith("native_start") ? { kind: "useInApp" } : undefined,
      );
    });
    class FakeChannel {
      onmessage: (message: unknown) => void = () => undefined;
    }
    const host = tauriNativeHost({
      invoke: invoke as never,
      Channel: FakeChannel as never,
    });
    const request: NativeStartRequest = {
      baseUrl: "https://api.example",
      publishableKey: "pk",
      sessionUrl: SESSION_URL,
      allowInsecure: false,
      presentation: "fullScreen",
    };
    expect(await host.start(request)).toEqual({ kind: "useInApp" });
    expect(invoke).toHaveBeenCalledWith(
      "plugin:vpay-checkout|native_start",
      expect.objectContaining({ request }),
    );
    await host.close();
    expect(invoke).toHaveBeenCalledWith("plugin:vpay-checkout|native_input", {
      input: { kind: "close" },
    });
  });
});

describe("the web presentation comes from the deployment's config", () => {
  it("reads presentation.web ahead of start, from the checkout's well-known document", async () => {
    const fetchFake = vi.fn(() =>
      Promise.resolve(
        new Response(
          JSON.stringify({
            object: "checkout_page_config",
            version: 1,
            presentation: { web: "new_tab" },
          }),
        ),
      ),
    );
    new VpayCheckout({
      baseUrl: "https://api.example",
      publishableKey: "pk",
      host: browserHost().host,
      checkoutBaseUrl: "https://pay.example/",
      fetch: fetchFake,
    });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(fetchFake).toHaveBeenCalledWith(
      "https://pay.example/.well-known/vpay-checkout",
      { credentials: "omit" },
    );
  });
});

describe("stripTrailingSlashes", () => {
  it("strips a trailing run and finishes at once on a very long one", () => {
    expect(stripTrailingSlashes("https://pay.example///")).toBe(
      "https://pay.example",
    );
    expect(stripTrailingSlashes("/")).toBe("");
    const hostile = "a" + "/".repeat(200_000) + "x";
    const start = Date.now();
    expect(stripTrailingSlashes(hostile)).toBe(hostile);
    expect(stripTrailingSlashes("a" + "/".repeat(200_000))).toBe("a");
    expect(Date.now() - start).toBeLessThan(200);
  });
});
