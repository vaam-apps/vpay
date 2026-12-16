import { Channel, invoke } from "@tauri-apps/api/core";

import type { NativeHost, NativeOutcome, NativeStartRequest } from "./types.js";

const START_COMMAND = "plugin:vpay-checkout|native_start";
const INPUT_COMMAND = "plugin:vpay-checkout|native_input";

/** Injected `invoke` and `Channel`, for tests. */
export interface TauriNativeHostDeps {
  invoke?: typeof invoke | undefined;
  Channel?: typeof Channel | undefined;
}

/**
 * The native sheet over the plugin's two commands. Inside the plugin the
 * sheet is drawn by Kotlin or Swift from views the Rust core produces; this
 * adapter forwards the request and the final outcome, and nothing else. The
 * per-view channel is held open only so the plugin has somewhere to send; no
 * view is read here.
 */
export function tauriNativeHost(deps: TauriNativeHostDeps = {}): NativeHost {
  const invokeImpl = deps.invoke ?? invoke;
  const ChannelImpl = deps.Channel ?? Channel;
  return {
    async start(request: NativeStartRequest): Promise<NativeOutcome> {
      const onView = new ChannelImpl<unknown>();
      onView.onmessage = (): void => undefined;
      return invokeImpl<NativeOutcome>(START_COMMAND, {
        request,
        onView,
      });
    },
    async close(): Promise<void> {
      await invokeImpl(INPUT_COMMAND, { input: { kind: "close" } });
    },
  };
}
