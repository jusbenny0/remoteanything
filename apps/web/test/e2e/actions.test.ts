import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { launch, Phone } from "./phone.ts";

for (const engine of ["chromium", "firefox"] as const) {
  describe(`actions and computers in ${engine}`, () => {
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
    const computer = () => phone.agent.world.computer;
    const runs = () =>
      phone.agent.log.flatMap((r) => (r.type === "remotes.run" ? [`${r.remote}/${r.control} ${r.value ?? ""}`.trim()] : []));
    const menu = async (name: string | RegExp) => {
      await button("Menu").click();
      await button(name).click();
    };
    const addNight = async () => {
      await button("Add").click();
      await button("Study lamp").click();
      await button(/Night$/).click();
      await button(/Night/).first().waitFor();
    };

    test("a button is added, pressed, kept and removed", async () => {
      await phone.pair();
      const { page } = phone;
      await menu("Quick actions");
      await addNight();
      await page.locator(".list-main").first().click();
      await phone.asked(() => runs().join() === "lamp/scene night", "the press");
      await page.reload();
      await page.locator(".list-main").first().click();
      await phone.asked(() => runs().length === 2, "the press after a reload");
      await button(/^Change/).click();
      await button("Remove from quick actions").click();
      await button("Add").waitFor();
      assert.deepEqual(await page.locator(".list-main").allInnerTexts(), ["Add"]);
    });

    test("a remote that was allowed meanwhile can be chosen", async () => {
      await phone.pair("#actions");
      phone.agent.world.unapproved = [];
      await button("Add").click();
      await button("Recording").click();
      await button("Record").waitFor();
    });

    test("a link presses one button without pairing, until it is removed", async () => {
      await phone.pair("#actions");
      const { page } = phone;
      await addNight();
      await button(/^Change/).click();
      await phone.pick("Works for", "a week");
      await button("Link and QR code").click();
      await page.locator(".qr").waitFor();
      const [given] = computer().links;
      assert.equal(given!.valid_until - given!.created, 7 * 86_400);

      const guest = await (await browser.newContext({ locale: "en-GB" })).newPage();
      let sockets = 0;
      guest.on("websocket", () => sockets++);
      await guest.goto(phone.address + given!.url);
      const press = guest.locator(".run");
      await press.waitFor();
      assert.deepEqual(computer().pressed, []);
      await press.click();
      await guest.getByText("Done").waitFor();
      assert.deepEqual(computer().pressed, [given!.name]);
      assert.equal(sockets, 0);

      await page.goBack();
      await page.locator("section .list-main").click();
      await button("Remove").click();
      await page.locator("section").waitFor({ state: "detached" });
      await press.click();
      await guest.getByText("This link no longer works.").waitFor();
      assert.equal(await press.count(), 0);
      await guest.context().close();
    });

    test("a touch on another computer goes there", async () => {
      const other = await Phone.open(browser);
      await phone.pair();
      const { page } = phone;
      await page.evaluate((address) => localStorage.setItem("computers", JSON.stringify([{ name: "Attic", address }])), new URL(other.address).host);
      await page.reload();
      await menu(/^Computers: studio/);
      // The page always asks for HTTPS, which the agent of the tests does not speak.
      const asked = page.waitForRequest((request) => request.url() === `https://${new URL(other.address).host}/`);
      await button(/^Attic/).click();
      await asked;
      await other.close();
    });

    test("the connection is told with the computer", async () => {
      await phone.pair("#computers");
      await button(/^studio/).click();
      const sheet = phone.page.getByRole("dialog", { name: "studio" });
      await sheet.getByText(/^\d+\sms$/).waitFor();
      await sheet.getByText("mouse and keyboard").waitFor();
    });

    test("another computer is added, woken and removed", async () => {
      await phone.pair();
      const { page } = phone;
      await menu(/^Computers: studio/);
      await button("Add").click();
      await page.getByLabel("Name").fill("Attic");
      await page.getByLabel("Address", { exact: true }).fill("192.168.7.7");
      await page.getByLabel("MAC address").fill("02:00:00:00:00");
      assert.ok(await button("Save").isDisabled());
      await page.getByLabel("MAC address").fill("02-00-00-00-00-03");
      await button("Save").click();
      await button("Change Attic").click();
      await button("Wake").click();
      await phone.asked(() => computer().woken.length === 1, "the packet");
      assert.deepEqual(computer().woken, ["02:00:00:00:00:03"]);
      await button("Remove").click();
      await button("Change Attic").waitFor({ state: "detached" });
      assert.deepEqual(computer().wake.machines.map(({ name }) => name), ["Workshop"]);
    });
  });
}
