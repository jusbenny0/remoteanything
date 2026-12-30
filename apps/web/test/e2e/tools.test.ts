import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { launch, Phone } from "./phone.ts";

for (const engine of ["chromium", "firefox"] as const) {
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
      assert.deepEqual(phone.problems.filter((text) => !text.includes("404")), []);
    });
    const button = (name: string | RegExp) => phone.page.getByRole("button", { name, exact: true });
    const computer = () => phone.agent.world.computer;

    test("the tools are in the list with the remotes and are found by other words", async () => {
      await phone.pair("#remotes");
      const { page } = phone;
      await page.getByRole("searchbox").fill("shut down");
      await button("Power").click();
      await button("Lock").waitFor();
      await page.goBack();
      await page.getByRole("searchbox").waitFor();
    });

    test("an application is found and started", async () => {
      await phone.pair("#own/apps");
      await phone.page.getByRole("searchbox").fill("kalk");
      await button("Kalkulačka").click();
      await phone.page.getByText("Starting Kalkulačka").waitFor();
      assert.deepEqual(computer().started, ["org.kde.kcalc"]);
    });

    test("windows are switched, closed and changed", async () => {
      await phone.pair("#own/windows");
      const { page } = phone;
      await button(/^Notes/).click();
      await phone.page.locator("[aria-current=true]", { hasText: "Notes" }).waitFor();
      await button("Maximize").click();
      await page.locator("[aria-pressed=true]", { hasText: "Maximize" }).waitFor();
      assert.equal(await button(/^Close/).count(), 1);
      await button(/^Timetable/).click();
      await button("Close Timetable – Firefox").click();
      await button("Close Timetable – Firefox").waitFor({ state: "detached" });
      await button("Desktop 2").click();
      await page.locator("[aria-pressed=true]", { hasText: "Desktop 2" }).waitFor();
    });

    test("a program is ended only after it was opened", async () => {
      await phone.pair("#own/tasks");
      await button(/^Memory/).click();
      const first = phone.page.locator(".list li").first();
      await first.getByText("soffice.bin").click();
      await button("Force").click();
      await phone.page.getByText("soffice.bin").waitFor({ state: "detached" });
      assert.deepEqual(computer().ended, [{ process: "14", force: true }]);
      assert.equal(await phone.page.locator("button", { hasText: "kwin_wayland" }).count(), 0);
    });

    test("files are walked through, opened, fetched and sent", async () => {
      await phone.pair("#own/files");
      const { page } = phone;
      await button(/^Downloads/).click();
      await button(/^Trip to the lake/).click();
      await page.getByText("map 1.png").waitFor();
      await button("Downloads").click();
      await button(/^timetable.pdf/).click();
      await button("Open there").click();
      await page.getByText("Opening timetable.pdf").waitFor();
      assert.deepEqual(computer().opened, ["Downloads/timetable.pdf"]);

      const coming = page.waitForEvent("download");
      await button("Download").click();
      const file = await coming;
      assert.equal(file.suggestedFilename(), "timetable.pdf");
      assert.equal(await readFile(await file.path(), "utf8"), "%PDF");

      const note = { name: "note č. 1.txt", mimeType: "text/plain", buffer: Buffer.from("ahoj") };
      await page.locator("input[type=file]").setInputFiles(note);
      await button(/^note č. 1.txt/).waitFor();
      assert.equal(computer().contents["Downloads/note č. 1.txt"], "ahoj");
      await page.locator("input[type=file]").setInputFiles(note);
      await page.getByText("It exists already.").waitFor();

      await button("Show hidden files").click();
      await button(/^.hidden/).waitFor();
    });

    test("a file is sent though choosing it hid the page, and one that fails holds up no other", async () => {
      await phone.pair("#own/files/Downloads");
      const { page, agent } = phone;
      await button(/^timetable.pdf/).waitFor();
      const file = (name: string) => ({ name, mimeType: "text/plain", buffer: Buffer.from(name) });
      const show = (state: string) =>
        page.evaluate((state) => {
          Object.defineProperty(document, "visibilityState", { value: state, configurable: true });
          document.dispatchEvent(new Event("visibilitychange"));
        }, state);
      await show("hidden");
      await page.locator("input[type=file]").setInputFiles([file("timetable.pdf"), file("b.txt")]);
      await button("Cancel").waitFor();
      assert.equal(agent.world.computer.contents["Downloads/b.txt"], undefined);
      await show("visible");
      await page.getByText(/timetable.pdf: .*It exists already/).waitFor();
      await button(/^b.txt/).waitFor();
      assert.equal(agent.world.computer.contents["Downloads/b.txt"], "b.txt");
    });

    test("an upload is seen and stopped from another folder", async () => {
      await phone.pair("#own/files/Downloads");
      const { page, agent } = phone;
      await button(/^timetable.pdf/).waitFor();
      agent.ignores.add("files.upload");
      await page.locator("input[type=file]").setInputFiles({ name: "b.txt", mimeType: "text/plain", buffer: Buffer.from("b") });
      await button("Back").click();
      await button(/^Downloads/).waitFor();
      await page.locator(".upload", { hasText: "b.txt" }).waitFor();
      await button("Cancel").click();
      await page.locator(".upload").waitFor({ state: "detached" });
      await button("Back").click();
      await page.getByRole("heading", { name: "Remotes" }).waitFor();
    });

    test("a long folder comes in parts, a long text stays here", async () => {
      computer().page = 2;
      await phone.pair("#own/files/Downloads");
      await button("Show more").click();
      await button(/^a recording/).waitFor();
      assert.equal(await button("Show more").count(), 0);

      await phone.page.goto(`${phone.address}/#own/clipboard`);
      await phone.page.getByRole("textbox", { name: "Clipboard" }).fill("ř".repeat(40_000));
      await button("Send to the computer").click();
      await phone.page.getByText("The text is too long to be sent.").waitFor();
    });

    test("the clipboard goes both ways", async () => {
      if (engine === "chromium") await phone.page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
      await phone.pair("#own/clipboard");
      const area = phone.page.getByRole("textbox", { name: "Clipboard" });
      await button("Copy to this device").click();
      await phone.page.getByText("Copied", { exact: true }).waitFor();
      if (engine === "chromium") {
        assert.equal(await phone.page.evaluate(() => navigator.clipboard.readText()), "Meet at the station at 8:05");
      }
      await area.fill("Příště v devět");
      await button("Send to the computer").click();
      await phone.page.getByText("Sent", { exact: true }).waitFor();
      assert.equal(computer().clipboard.text, "Příště v devět");
    });

    test("sound goes to another output, and a program is quieter", async () => {
      await phone.pair("#media");
      await button("Sound").click();
      await button("Headphones").click();
      await phone.asked(() => computer().audio.outputs[1]!.active === true, "the output");
      await phone.page.getByRole("slider", { name: "Firefox" }).fill("0.3");
      await phone.asked(() => computer().audio.programs[0]!.level === 0.3, "the level");
      await button("Mute, Calls").click();
      await phone.asked(() => !computer().audio.programs[1]!.muted, "the program");
    });

    test("shutting down asks once more, a plan can be cancelled", async () => {
      await phone.pair("#own/power");
      const { page } = phone;
      await button("Shut down").click();
      assert.deepEqual(computer().done, []);
      await button("Really shut down").click();
      await phone.asked(() => computer().done.includes("power_off"), "shutting down");

      for (const [name, sure] of [["Hibernate", "Really hibernate"], ["Log out", "Really log out"], ["Restart", "Really restart"]] as const) {
        await button(name).click();
        await button(sure).waitFor();
      }
      assert.deepEqual(computer().done, ["power_off"]);

      await phone.pick("When", "in 30 min");
      await button("Shut down").click();
      await button("Really shut down").waitFor();
      assert.equal(phone.agent.log.some((r) => r.type === "power.schedule"), false);
      await button("Really shut down").click();
      await page.getByText("Shut down in 30 min").waitFor();
      await button("Cancel").click();
      await page.getByText("Shut down in 30 min").waitFor({ state: "detached" });
      assert.deepEqual(computer().done, ["power_off"]);
    });

    test("sound is switched off and on beside every volume", async () => {
      await phone.pair("#own/sound");
      const main = button(/^Mute, /).first();
      await main.click();
      await phone.asked(() => computer().audio.outputs[0]!.muted, "silence");
      await phone.page.locator(".mute[aria-pressed=true]").first().waitFor();
      await main.click();
      await phone.asked(() => !computer().audio.outputs[0]!.muted, "the sound");
    });

    test("a list is chosen from with the keyboard alone", async () => {
      await phone.pair("#own/power");
      const { page } = phone;
      const opener = button("When: Now");
      await opener.focus();
      await page.keyboard.press("Enter");
      await page.locator("[role=option]:focus", { hasText: "Now" }).waitFor();
      await page.keyboard.press("ArrowDown");
      await page.keyboard.press("ArrowDown");
      await page.keyboard.press("Enter");
      await button("When: in 30 min").waitFor();
      await page.locator("dialog[open]").waitFor({ state: "detached" });
      await page.locator(".pick:focus").waitFor();
      await page.keyboard.press("Enter");
      await page.keyboard.press("Escape");
      await button("When: in 30 min").waitFor();
    });

    test("what this computer cannot do says so", async () => {
      phone.agent.features = phone.agent.features.filter((name) => name !== "audio");
      await phone.pair("#own/sound");
      await phone.page.getByText("This computer cannot do that.").waitFor();
    });

    test("the number to compare is shown until the person decided", async () => {
      const { agent, page } = phone;
      let decide = (_: boolean) => {};
      let number = "";
      agent.accept = (_, code) => {
        number = `${code.slice(0, 3)} ${code.slice(3)}`;
        return new Promise((resolve) => (decide = resolve));
      };
      await page.goto(`${phone.address}/${agent.invite()}`);
      await page.getByRole("heading", { name: "Confirm on the computer if it shows the same number" }).waitFor();
      assert.equal(await page.locator(".pair-code").innerText(), number);
      decide(true);
      await page.locator(".dock").waitFor();
    });

    test("what is not allowed says how to allow it", async () => {
      phone.agent.permissions = ["input"];
      await phone.pair("#remotes");
      assert.equal(await button(/^Files/).count(), 0);
      await phone.page.getByRole("searchbox").fill("files");
      await button(/^Files/).first().click();
      await phone.page.getByText("ractl allow ID files").waitFor();
    });
  });
}
