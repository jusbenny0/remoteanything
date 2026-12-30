import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import type { Engine } from "./phone.ts";
import { launch, Phone } from "./phone.ts";

for (const engine of ["chromium", "firefox"] satisfies Engine[]) {
  describe(engine, () => {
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
      assert.deepEqual(phone.problems, []);
    });

    const button = (name: string) => phone.page.getByRole("button", { name, exact: true });
    const runs = () => phone.agent.log.filter((r) => r.type === "remotes.run");

    test("media: controls, and follows what happens on the computer", async () => {
      await phone.pair();
      const { page, agent } = phone;
      await button("Media").click();
      await page.getByRole("heading", { name: "Slow Train North" }).waitFor();
      await button("Pause").click();
      await button("Play").waitFor();
      assert.equal(agent.world.players[0]!.status, "paused");
      await button("Next").click();
      await page.getByRole("heading", { name: "Over the Hills" }).waitFor();
      await button("Repeat off").click();
      await button("Repeat all").waitFor();
      await page.getByRole("slider", { name: "Position" }).fill("120000");
      await phone.asked((log) => log.some((r) => r.type === "media.set" && r.position_ms === 120_000), "a seek");
      await page.getByRole("slider", { name: "Volume" }).fill("0.8");
      await phone.asked(() => agent.world.volume.level === 0.8, "the volume");

      agent.world.volume = { level: 0.1, muted: true };
      agent.world.players = [];
      agent.changed();
      await page.getByText("Nothing is playing").waitFor();
      assert.equal(await button("Mute, Volume").getAttribute("aria-pressed"), "true");
    });

    test("media works with an agent that does not report changes", async () => {
      phone.agent.features = [];
      await phone.pair();
      await button("Media").click();
      await phone.page.getByRole("heading", { name: "Slow Train North" }).waitFor();
      phone.agent.world.players[0]!.title = "Something Else";
      await phone.page.getByRole("heading", { name: "Something Else" }).waitFor();
    });

    test("remotes: the fitting one first, then favourites; search and approval", async () => {
      phone.agent.world.active = { remotes: ["slides"] };
      await phone.pair();
      const { page } = phone;
      await button("Remotes").click();
      const names = () => page.locator(".list-text > span").allInnerTexts();
      await page.getByRole("region", { name: "In use" }).getByText("Slides").waitFor();
      await button("Study lamp, favourite").click();
      assert.deepEqual((await names()).slice(0, 3), ["Slides", "Study lamp", "Applications"]);
      await page.getByRole("searchbox").fill("ctec");
      assert.deepEqual(await names(), ["Čtečka"]);
      await page.getByRole("searchbox").fill("rec");
      await page.getByRole("button", { name: "Recording", exact: true }).click();
      await page.getByText("ractl approve later").waitFor();
      phone.agent.world.unapproved = [];
      await button("Record").waitFor();
    });

    test("a remote opens from the list, Back returns, and a reload stays in it", async () => {
      await phone.pair("#remotes");
      const { page } = phone;
      await page.getByRole("button", { name: "Slides", exact: true }).click();
      await page.getByRole("heading", { name: "Slides" }).waitFor();
      await button("Next").click();
      await phone.asked(() => runs().length === 1, "a run");
      assert.deepEqual({ ...runs()[0], id: 0 }, { type: "remotes.run", id: 0, remote: "slides", control: "next" });
      await page.reload();
      await button("Next").waitFor();
      await button("Mouse").click();
      await button("Mouse").click();
      await button("Next").waitFor();
    });

    test("controls with a value show it and set it", async () => {
      await phone.pair("#remote/lamp");
      const { page, agent } = phone;
      await page.getByText("21.5 °C").waitFor();
      await button("Lamp").and(page.locator("[aria-pressed=true]")).click();
      await phone.asked(() => agent.world.states.lamp!.power === false, "the switch");
      await button("Film").click();
      await button("Film").and(page.locator("[aria-pressed=true]")).waitFor();
      await page.getByRole("slider", { name: "Brightness" }).fill("85");
      await phone.asked(() => agent.world.states.lamp!.level === 85, "the slider");
    });

    test("extra rows wait for a pull or a tap", async () => {
      await phone.pair("#remote/reading");
      const { page } = phone;
      await button("Up").waitFor();
      assert.equal(await button("Larger").count(), 0);
      await button("More buttons").click();
      await button("Larger").click();
      await phone.asked(() => runs().length === 1, "the extra button");
      await button("More buttons").click();
      await button("Larger").waitFor({ state: "detached" });

      const box = (await button("More buttons").boundingBox())!;
      const x = box.x + box.width / 2;
      const pull = async (from: number, to: number) => {
        await page.mouse.move(x, from);
        await page.mouse.down();
        await page.mouse.move(x, to, { steps: 4 });
        await page.mouse.up();
      };
      await pull(box.y + 10, box.y - 80);
      await button("Larger").waitFor();
      await pull(box.y + 10, box.y + 70);
      await button("Larger").waitFor({ state: "detached" });
    });

    test("text goes to the remote, and its output is shown", async () => {
      await phone.pair("#remote/browser");
      phone.agent.world.output = "3 results\n";
      await phone.page.getByRole("textbox", { name: "Search the web" }).fill("vlaky");
      await phone.page.keyboard.press("Enter");
      await phone.page.getByText("3 results").waitFor();
      assert.equal(runs()[0]?.value, "vlaky");
    });

    test("a held button repeats, and a key is held as long as its button", async () => {
      await phone.pair("#remote/video");
      const { page, agent } = phone;
      await button("Back 10 s").hover();
      await page.mouse.down();
      await phone.asked(() => runs().length >= 4, "repeats");
      await page.mouse.up();
      await page.waitForTimeout(250);
      const count = runs().length;
      await page.waitForTimeout(250);
      assert.equal(runs().length, count);

      await page.goto(`${phone.address}/#remote/game`);
      await button("Left").hover();
      await page.mouse.down();
      await phone.asked((log) => log.at(-1)?.type === "key.event", "the key");
      await page.mouse.up();
      await phone.asked((log) => JSON.stringify(log.at(-1)).includes("up"), "the release");
      assert.ok(agent.log.some((r) => r.type === "key.event" && r.key === "left" && r.action === "down"));
    });
  });
}
