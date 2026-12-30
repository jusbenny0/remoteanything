import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import type { Remote } from "../../src/protocol/messages.ts";
import { launch, Phone } from "./phone.ts";

for (const engine of ["chromium", "firefox"] as const) {
  describe(`editor in ${engine}`, () => {
    let browser: Browser;
    let phone: Phone;
    before(async () => {
      browser = await launch(engine);
    });
    after(() => browser.close());
    beforeEach(async () => {
      phone = await Phone.open(browser);
    });
    afterEach(async () => {
      await phone.close();
      assert.deepEqual(phone.problems.filter((text) => !text.includes("404")), []);
    });
    const button = (name: string | RegExp) => phone.page.getByRole("button", { name, exact: true });
    const field = (name: string) => phone.page.getByLabel(name, { exact: true });
    const saved = (id: string) => phone.agent.world.saved.get(id);

    test("a remote is written, saved, changed and removed", async () => {
      await phone.pair("#remotes");
      const { page } = phone;
      await button("New remote").click();
      await button("Own remote").click();
      // The sheet gives the focus back as it closes.
      await page.locator("dialog[open]").waitFor({ state: "detached" });
      await field("Name").fill("Workshop");
      await button("Add a button").click();
      await field("Label").fill("Refresh");
      await field("Press keys").fill("F5");
      await button("Done").click();
      await button("Add a button").click();
      await button("Move up").click();
      await button("Done").click();

      // It is not finished, so saving leads to what is missing.
      await button("Save").click();
      await page.getByText("This is not finished yet.").waitFor();
      await phone.pick("Kind", "Slider");
      await field("Label").fill("Light");
      await field("Run command").fill('lamp --level "{value}"');
      await page.reload();
      assert.equal(await field("Run command").inputValue(), "lamp --level {value}");
      await button("Move right").click();
      await button("Done").click();
      await button("Save").click();
      await page.getByText("ractl approve workshop").waitFor();
      assert.deepEqual(saved("workshop"), {
        format: 1,
        id: "workshop",
        name: "Workshop",
        permissions: ["input", "command"],
        rows: [
          {
            controls: [
              { type: "button", id: "c1", label: "Refresh", actions: [{ do: "keys", keys: "f5" }] },
              { type: "slider", id: "c2", label: "Light", min: 0, max: 100, step: 1, actions: [{ do: "command", argv: ["lamp", "--level", "{value}"] }] },
            ],
          },
        ],
      });

      await button("Edit").click();
      await button("Refresh").click();
      await button("Remove").click();
      await button("Refresh").waitFor({ state: "detached" });
      await button("Save").click();
      await page.getByText("ractl approve workshop").waitFor();
      assert.equal(saved("workshop")!.rows[0]!.controls.length, 1);
      await button("Remove").click();
      await button("Really remove").click();
      await page.getByRole("searchbox").waitFor();
      assert.equal(saved("workshop"), undefined);
    });

    test("translations, extra rows and jumps survive a change", async () => {
      const translations = { cs: { Workshop: "Dílna", Refresh: "Obnovit" } };
      const control = { type: "button", id: "c1", label: "Refresh", actions: [{ do: "keys", keys: "f5" }] };
      const remote = { format: 1, id: "workshop", name: "Workshop", rows: [{ more: true, controls: [control] }], translations } as Remote;
      phone.agent.world.perform({ type: "remotes.save", remote });
      await phone.pair("#remote/workshop");
      await button("Edit").click();
      await button("Add a button").click();
      await field("Label").fill("Again");
      await phone.pick("What it does", "Skip in media");
      await phone.pick("Skip in media", "Back 30\u00a0s");
      await button("Done").click();
      await button("Save").click();
      await phone.page.getByText("ractl approve workshop").waitFor();
      const after = saved("workshop")!;
      assert.deepEqual(after.rows, [
        { more: true, controls: [control] },
        { controls: [{ type: "button", id: "c2", label: "Again", actions: [{ do: "media_seek", offset_ms: -30_000 }] }] },
      ]);
      assert.deepEqual([...after.permissions!].sort(), ["input", "media"]);
      assert.deepEqual(after.translations, translations);
    });

    test("remotes of others offer no change", async () => {
      await phone.pair("#remote/later");
      await phone.page.getByText("ractl approve later").waitFor();
      await phone.page.waitForTimeout(200);
      assert.equal(await button("Edit").count(), 0);
    });
  });
}
