#!/usr/bin/env node
// The docs' length limits, checked on every tracked Markdown page.
//
//   node tools/docs/page-length.mjs
//
// A page is at most 2,400 words (`wc -w`, code blocks included): about ten
// minutes of reading. AGENTS.md and CLAUDE.md are at most 400 words each,
// because an agent reads them on every turn. CHANGELOGs, licences and
// vendored skills are not checked. tools/docs/long-pages.txt lists the pages
// that code reads or names and that are over the limit: a gate, a test, an
// alert or a boot message depends on each, so cutting one is a code change.
// Exit 1 on a page over its limit and not listed, or a listed page that is
// gone or back under the limit.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const PAGE = 2400;
const GUIDE = 400;
const GUIDES = new Set(["AGENTS.md", "CLAUDE.md"]);
const SKIP =
  /(^|\/)(CHANGELOG|LICENSE)[^/]*$|(^|\/)\.(agents|claude)\/skills\/|(^|\/)node_modules\//;

const words = (path) =>
  readFileSync(path, "utf8").split(/\s+/).filter(Boolean).length;
const tracked = execFileSync("git", ["ls-files", "-z", "*.md"], {
  encoding: "utf8",
})
  .split("\0")
  .filter((path) => path && !SKIP.test(path));
const listed = new Set(
  readFileSync("tools/docs/long-pages.txt", "utf8")
    .split("\n")
    .map((line) => line.replace(/#.*/, "").trim())
    .filter(Boolean),
);

const problems = [];
for (const path of tracked) {
  const limit = GUIDES.has(path) ? GUIDE : PAGE;
  const count = words(path);
  if (count > limit && !listed.has(path)) {
    problems.push(`${path}: ${count} words, over ${limit}`);
  }
  if (count <= limit && listed.has(path)) {
    problems.push(`${path}: ${count} words; remove it from long-pages.txt`);
  }
}
for (const path of listed) {
  if (!tracked.includes(path)) {
    problems.push(`${path}: listed in long-pages.txt, but not tracked`);
  }
}
if (problems.length > 0) {
  console.error(`page-length: ${problems.length} problem(s):`);
  for (const problem of problems) console.error(`  - ${problem}`);
  process.exit(1);
}
console.log(
  `page-length: ok — ${tracked.length} page(s) checked: each within ${PAGE} words, the agent guides within ${GUIDE}, ${listed.size} listed exception(s)`,
);
