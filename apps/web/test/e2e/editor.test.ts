import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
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
      await field("Name").fill("Workshop");
      await button("Add a row").click();
      await field("Label").fill("Refresh");
      await field("Press keys").fill("F5");
      await button("Done").click();
      await button("Add beside").click();
      await button("Done").click();

      // It is not finished, so saving leads to what is missing.
      await button("Save").click();
      await page.getByText("This is not finished yet.").waitFor();
      await page.getByRole("combobox", { name: "Kind" }).selectOption({ label: "Slider" });
      await field("Label").fill("Light");
      await field("Run command").fill('lamp --level "{value}"');
      await page.reload();
      assert.equal(await field("Run command").inputValue(), "lamp --level {value}");
      await button("Move down").click();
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

    test("remotes of others offer no change", async () => {
      await phone.pair("#remote/later");
      await phone.page.getByText("ractl approve later").waitFor();
      await phone.page.waitForTimeout(200);
      assert.equal(await button("Edit").count(), 0);
    });
  });
}
