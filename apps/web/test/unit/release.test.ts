import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { isLater, problemOf } from "../../src/state/release.ts";

test("the reasons of the agent are understood", async () => {
  const cases = {
    signature: [
      "cannot look for the new version: the signature of the release is not right",
      "cannot look for the new version: the signature of the release is damaged",
      "cannot look for the new version: the release is not signed",
    ],
    download: ["the download failed: timeout", "the download is damaged, its checksum does not fit", "cannot look for the new version: io: refused"],
    wentBack: ["the version from before runs again: version 9.0.0 does not start", "the version from before runs again: the download"],
    other: ["the helper for the update did not work", ""],
  };
  for (const [problem, messages] of Object.entries(cases)) for (const message of messages) assert.equal(problemOf(message), problem, message);
  // They are still the words of the agent.
  const agent = await readFile(new URL("../../../../crates/daemon/src/update.rs", import.meta.url), "utf8");
  for (const words of [
    "cannot look for the new version",
    "the signature of the release is not right",
    "the signature of the release is damaged",
    "the release is not signed",
    "the download failed",
    "the download is damaged",
    "the version from before runs again",
    "the version from before did not start again",
  ]) {
    assert.ok(agent.includes(`"${words}`), words);
  }
});

test("versions are compared by their numbers", () => {
  assert.ok(isLater("0.10.0", "0.9.9") && isLater("1.0.0", "0.9.9") && isLater("0.2.1", "0.2.0"));
  assert.ok(!isLater("0.2.0", "0.2.0") && !isLater("0.2.0", "0.3.0") && !isLater("0.9.9", "1.0.0"));
});
