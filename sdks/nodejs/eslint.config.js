import { vpayEslintConfig } from "@vpay/config/eslint";

export default [
  // Build outputs of `cargo xtask build-wasm` (wasm-bindgen's generated glue),
  // not source.
  { ignores: ["wasm/**", "wasm-test/**"] },
  ...vpayEslintConfig({ tsconfigRootDir: import.meta.dirname }),
];
