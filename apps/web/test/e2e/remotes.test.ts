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

    test("opens with the list, not where somebody was last", async () => {
      await phone.pair();
      const { page, address } = phone;
      await phone.row("Media").click();
      await page.getByRole("heading", { name: "Slow Train North" }).waitFor();
      await page.goto("about:blank");
      await page.goto(`${address}/`);
      await phone.row("Media").waitFor();
      assert.equal(await page.evaluate(() => location.hash), "#remotes");
    });

    test("is back at the list after a long time away, and stays after a short one", async () => {
      await phone.pair();
      const { page } = phone;
      const away = (minutes: number) =>
        page.evaluate((ms) => {
          const now = Date.now;
          const turn = (hidden: boolean) => {
            Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
            document.dispatchEvent(new Event("visibilitychange"));
          };
          turn(true);
          const back = now() + ms;
          Date.now = () => back;
          turn(false);
          Date.now = now;
        }, minutes * 60_000);
      await phone.row("Media").click();
      await page.getByRole("heading", { name: "Slow Train North" }).waitFor();
      await away(2);
      await page.waitForTimeout(300);
      assert.equal(await page.evaluate(() => location.hash), "#media");
      await away(11);
      await phone.row("Media").waitFor();
      assert.equal(await page.evaluate(() => location.hash), "#remotes");

      // Also from a remote whose address was opened.
      await phone.row("Media").click();
      await page.getByRole("heading", { name: "Slow Train North" }).waitFor();
      await page.goto(`${phone.address}/#remote/slides`);
      await button("Next").waitFor();
      await away(11);
      await phone.row("Media").waitFor();

      // Not from a text that is half written.
      await page.getByRole("searchbox").fill("sli");
      await phone.row("Slides").click();
      await button("Next").waitFor();
      await page.goto(`${phone.address}/#keyboard`);
      await page.getByRole("textbox").first().fill("Dear");
      await away(11);
      await page.waitForTimeout(300);
      assert.equal(await page.evaluate(() => location.hash), "#keyboard");
    });

    test("media: controls, and follows what happens on the computer", async () => {
      await phone.pair();
      const { page, agent } = phone;
      await phone.row("Media").click();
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

    test("two players of one application are told apart by what they play, and the sound by its output", async () => {
      const { page, agent } = phone;
      const [one] = agent.world.players;
      const long = "A very long title of a recording that somebody has put there";
      agent.world.players = [
        { ...one!, id: "a.1", name: "Browser" },
        { ...one!, id: "a.2", name: "Browser", title: long, status: "paused" },
        { ...one!, id: "b", name: "Player", title: "Other" },
      ];
      await phone.pair("#media");
      const tabs = page.getByRole("radiogroup", { name: "Player" });
      await tabs.getByText("Slow Train North").waitFor();
      assert.deepEqual(await tabs.locator("label").allInnerTexts(), ["Slow Train North", "A very long title of a record…", "Player"]);
      await tabs.getByRole("radio", { name: "A very long title" }).check();
      await page.getByRole("heading", { name: long }).waitFor();
      await button("Sound: Speakers").getByText("Speakers").waitFor();
      agent.world.computer.audio.outputs.forEach((output) => (output.active = !output.active));
      agent.changed();
      await button("Sound: Headphones").getByText("Headphones").waitFor();
    });

    test("the list is where it was when somebody comes back", async () => {
      await phone.pair();
      const { page } = phone;
      await page.setViewportSize({ width: 412, height: 560 });
      const list = page.locator(".home");
      const top = () => list.evaluate((node) => node.scrollTop);
      for (const back of [() => button("Back").click(), () => page.goBack()]) {
        await phone.row("Running programs").scrollIntoViewIfNeeded();
        await list.evaluate((node) => (node.scrollTop -= 20));
        await page.waitForTimeout(100);
        const before = await top();
        assert.ok(before > 100, `${before}`);
        await phone.row("Running programs").click();
        await page.getByRole("heading", { name: "Running programs" }).waitFor();
        await back();
        await list.waitFor();
        await page.waitForTimeout(200);
        assert.equal(await top(), before);
      }
    });

    test("media works with an agent that does not report changes", async () => {
      phone.agent.features = [];
      await phone.pair();
      await phone.row("Media").click();
      await phone.page.getByRole("heading", { name: "Slow Train North" }).waitFor();
      phone.agent.world.players[0]!.title = "Something Else";
      await phone.page.getByRole("heading", { name: "Something Else" }).waitFor();
    });

    test("remotes: the fitting one first, then favourites; search and approval", async () => {
      phone.agent.world.active = { remotes: ["slides"] };
      await phone.pair();
      const { page } = phone;
      const names = () => page.locator(".list .list-text > span").allInnerTexts();
      await page.getByRole("region", { name: "In use" }).getByText("Slides").waitFor();
      assert.deepEqual((await names()).slice(0, 4), ["Slides", "Mouse", "Keyboard", "Media"]);
      assert.deepEqual((await names()).filter((name) => /Free space|Recording/.test(name)), []);
      // Only what is a favourite has a star, so that the others stay plain.
      assert.equal(await page.getByRole("button", { name: /favourite$/ }).count(), 3);
      // The line for Slides has only just come, and a press in that moment does not count.
      await page.waitForTimeout(500);
      await button("Study lamp").click();
      await button("Study lamp, favourite").click();
      await button("Back").click();
      await page.getByRole("region", { name: "Favourites" }).waitFor();
      assert.deepEqual((await names()).slice(0, 6), ["Slides", "Mouse", "Keyboard", "Media", "Study lamp", "Applications"]);
      await page.getByRole("region", { name: "Favourites" }).getByText("Study lamp").waitFor();
      await page.getByRole("searchbox").fill("ctec");
      assert.deepEqual(await names(), ["Čtečka"]);
      await page.getByRole("searchbox").fill("rec");
      await page.getByRole("button", { name: /^Recording/ }).click();
      await page.getByText("ractl approve later").waitFor();
      phone.agent.world.unapproved = [];
      await button("Record").waitFor();
    });

    test("remotes of the catalogue speak Czech, others stay as they were written", async () => {
      const czech = await Phone.open(browser, { locale: "cs-CZ" });
      await czech.pair("#remotes");
      const { page } = czech;
      const named = (name: string) => page.getByRole("button", { name, exact: true });
      await named("Study lamp").waitFor();
      for (const query of ["prohl", "brow"]) {
        await page.getByRole("searchbox").fill(query);
        await named("Lupa").waitFor({ state: "detached" });
        await named("Prohlížeč").waitFor();
      }
      await named("Prohlížeč").click();
      await page.getByRole("heading", { name: "Prohlížeč" }).waitFor();
      await named("Zavřít kartu").click();
      await czech.asked((log) => log.some((r) => r.type === "remotes.run" && r.control === "close"), "the control itself");
      await page.goto(`${czech.address}/#actions/add/slides`);
      await named("Další").waitFor();
      await czech.close();
    });

    test("ready-made remotes are switched on and off", async () => {
      await phone.pair("#remotes");
      const { page, agent } = phone;
      const item = (name: string) => page.getByRole("switch", { name, exact: true });
      await page.getByRole("searchbox").fill("free");
      await page.locator("li", { hasText: "Free space" }).getByText("Program not installed").waitFor();
      await page.getByRole("searchbox").fill("");
      await button("New remote").click();
      await button("Ready-made remotes").click();
      assert.ok(await item("Browser").isChecked());
      assert.equal(await item("Kodi").isVisible(), false);
      await page.getByText("Program not installed").click();
      await item("Kodi").waitFor();

      await item("Music").check();
      await phone.asked(() => agent.world.remotes.some(({ id }) => id === "music"), "the remote");
      await item("Browser").uncheck();
      await phone.asked(() => !agent.world.remotes.some(({ id }) => id === "browser"), "its end");
      await page.getByRole("searchbox").fill("ko");
      await item("Music").waitFor({ state: "detached" });
      assert.ok(await item("Kodi").isVisible());

      agent.refuses.set("catalogue.enable", "forbidden");
      await item("Kodi").click();
      await page.locator(".bar-status span").waitFor();
      assert.equal(await item("Kodi").isChecked(), false);

      await page.goBack();
      await button("Music").waitFor();
      assert.equal(await button("Browser").count(), 0);
    });

    test("a ready-made remote that only the computer can allow says so and then opens", async () => {
      const { page, agent } = phone;
      agent.world.unapproved = ["music"];
      await phone.pair("#remotes/ready");
      await page.getByRole("switch", { name: "Music" }).click();
      await page.getByText("ractl approve music").waitFor();
      await page.getByRole("heading", { name: "Music" }).waitFor();
      agent.world.unapproved = [];
      agent.world.perform({ type: "catalogue.enable", remote: "music" });
      await page.getByText("ractl approve music").waitFor({ state: "detached" });
      await button("Back").click();
      await button("Music").waitFor();
    });

    test("what was decided on the computer says so", async () => {
      const { page, agent } = phone;
      const entry = agent.world.catalogue.find(({ id }) => id === "music")!;
      Object.assign(entry, { decided: true });
      agent.world.unapproved = ["music"];
      await phone.pair("#remotes/ready");
      await page.getByRole("switch", { name: "Music" }).click();
      await page.getByText("Turned off on the computer, turn it on there.").waitFor();
      assert.equal(await page.getByRole("switch", { name: "Music" }).isChecked(), false);
      assert.equal(new URL(page.url()).hash, "#remotes/ready");
    });

    test("ready-made remotes that the computer turned off are not offered any more", async () => {
      const { page, agent } = phone;
      await phone.pair("#remotes");
      await button("New remote").click();
      await button("Ready-made remotes").click();
      await page.getByRole("switch", { name: "Music" }).waitFor();
      agent.refuses.set("catalogue.enable", "unavailable");
      agent.refuses.set("catalogue.list", "unavailable");
      await page.getByRole("switch", { name: "Music" }).click();
      await page.getByText("Ready-made remotes are off on the computer.").waitFor();
      await button("New remote").click();
      await page.getByLabel("Name", { exact: true }).waitFor();
    });

    test("ready-made remotes that the computer allowed meanwhile are offered", async () => {
      const { page, agent } = phone;
      agent.features = agent.features.filter((name) => name !== "catalogue");
      await phone.pair("#remotes");
      await button("New remote").click();
      await button("Ready-made remotes").click();
      await page.getByRole("switch", { name: "Music" }).waitFor();
    });

    test("without ready-made remotes their address leads to the list", async () => {
      const { page, agent } = phone;
      agent.features = agent.features.filter((name) => name !== "catalogue");
      agent.refuses.set("catalogue.list", "bad_request");
      await phone.pair("#remotes/ready");
      await page.getByRole("heading", { name: "Remotes", exact: true }).waitFor();
      await button("Slides").waitFor();
      assert.equal(new URL(page.url()).hash, "#remotes");
      assert.equal(await page.locator(".bar-status").innerText(), "");
    });

    test("a switch keeps the focus when its remote moves to the others", async () => {
      const { page } = phone;
      await phone.pair("#remotes/ready");
      await page.getByText("Program not installed").click();
      const kodi = page.getByRole("switch", { name: "Kodi" });
      await kodi.focus();
      await page.keyboard.press("Space");
      await page.locator(".list-page > .list").getByRole("switch", { name: "Kodi" }).and(page.locator(":focus")).waitFor();
      await page.keyboard.press("Space");
      await page.locator("details").getByRole("switch", { name: "Kodi" }).and(page.locator(":focus")).waitFor();
    });

    for (const [did, code] of [["turned off", "not_approved"], ["removed", "not_found"]] as const) test(`a remote that another phone ${did} says so and leads to the list`, async () => {
      const { page, agent } = phone;
      await phone.pair("#remote/slides");
      await button("Next").waitFor();
      agent.world.perform({ type: "catalogue.disable", remote: "slides" });
      agent.refuses.set("remotes.run", code);
      await button("Next").click();
      await page.getByText("This remote was turned off.").waitFor();
      await page.getByRole("status").getByRole("button", { name: "Remotes" }).click();
      await page.getByRole("searchbox").waitFor();
      assert.equal(await button("Slides").count(), 0);
    });

    test("a remote without its program offers to start it", async () => {
      const { page, agent } = phone;
      const app = agent.world.computer.apps[0]!;
      agent.world.remotes.find(({ id }) => id === "slides")!.apps = [app.id, "another"];
      agent.refuses.set("remotes.run", "not_found");
      await phone.pair("#remote/slides");
      await button("Next").click();
      await page.getByText("The program is not running.").waitFor();
      await page.getByRole("status").getByRole("button", { name: "Start" }).click();
      await phone.asked((log) => log.some((r) => r.type === "apps.start" && r.app === app.id), "the application");
    });

    test("nobody is offered a new remote without being allowed to add one", async () => {
      const { agent } = phone;
      agent.features = agent.features.filter((name) => name !== "edit");
      await phone.pair("#remotes");
      await button("Slides").waitFor();
      assert.equal(await button("New remote").count(), 0);
    });

    test("an agent without ready-made remotes leads straight to an own one", async () => {
      const { agent } = phone;
      agent.features = agent.features.filter((name) => name !== "catalogue");
      agent.refuses.set("catalogue.list", "bad_request");
      await phone.pair("#remotes");
      await button("New remote").click();
      await phone.page.getByLabel("Name", { exact: true }).waitFor();
    });

    test("the remote for the application in use comes and goes, but never under a finger", async () => {
      const { page, agent } = phone;
      const use = (...remotes: string[]) => {
        agent.world.active = { remotes };
        agent.changed();
      };
      await phone.pair();
      const inUse = page.getByRole("region", { name: "In use" });
      const mouse = page.getByRole("region", { name: "Favourites" }).locator(".list-main").first();
      const height = async () => (await mouse.boundingBox())!.y;
      const before = await height();
      assert.equal(await inUse.count(), 0);

      await page.mouse.move(200, before + 20);
      await page.mouse.down();
      use("slides", "lamp");
      await page.waitForTimeout(700);
      assert.equal(await height(), before);
      await page.mouse.move(5, before + 20);
      await page.mouse.up();
      await inUse.waitFor();
      assert.deepEqual(await inUse.locator(".list-text > span").allInnerTexts(), ["Slides"]);
      assert.equal(await inUse.locator("h2").count(), 0);
      // Another one takes the same line, and nothing below it moves.
      const now = await height();
      assert.ok(now > before);
      use("video");
      await inUse.getByText("Video player").waitFor();
      assert.equal(await height(), now);
      // Neither one that is not allowed nor one without its program.
      use("later", "disk");
      await inUse.waitFor({ state: "detached" });
      assert.equal(await height(), before);

      // A press right after the lines have moved was meant for something else.
      await page.waitForTimeout(500);
      await page.evaluate(() => {
        const press = () => document.querySelector(".home .list-main")!.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 }));
        new MutationObserver((_, observer) => {
          if (!document.querySelector("[aria-label='In use']")) return;
          observer.disconnect();
          press();
        }).observe(document.querySelector(".home")!, { childList: true });
      });
      use("slides");
      await inUse.waitFor();
      await page.waitForTimeout(500);
      assert.equal(new URL(page.url()).hash, "#remotes");
      await inUse.getByText("Slides").click();
      await page.getByRole("heading", { name: "Slides" }).waitFor();
    });

    test("a favourite is put away in the list, and put back where it is open", async () => {
      await phone.pair();
      const { page } = phone;
      await button("Media, favourite").click();
      await page.getByRole("region", { name: "All" }).getByText("Media", { exact: true }).waitFor();
      await page.reload();
      await page.getByRole("region", { name: "All" }).getByText("Media", { exact: true }).click();
      await button("Media, favourite").click();
      await button("Back").click();
      await page.getByRole("region", { name: "Favourites" }).getByText("Media", { exact: true }).waitFor();
    });

    test("the arrow leads back to the list, and only there is the menu", async () => {
      await phone.pair("#remotes");
      const { page } = phone;
      await button("Menu").click();
      await page.locator(".menu-drawer[open]").waitFor();
      assert.deepEqual(await page.locator(".menu-drawer .menu-entry").allInnerTexts(), ["Remotes", "Computers", "Quick actions", "Settings"]);
      await page.keyboard.press("Escape");
      await page.locator("dialog[open]").waitFor({ state: "detached" });
      await page.getByRole("button", { name: "Slides", exact: true }).click();
      await button("Back").waitFor();
      assert.equal(await button("Menu").count(), 0);
      await button("Back").click();
      await page.getByRole("heading", { name: "Remotes" }).waitFor();
      assert.equal(await button("Back").count(), 0);
      // Opened by its address there is no way to walk back, but there is still a list.
      await page.goto(`${phone.address}/#own/files/Downloads`);
      await button("Back").click();
      await page.getByRole("heading", { name: "Files" }).waitFor();
      await button("Back").click();
      await page.getByRole("heading", { name: "Remotes" }).waitFor();
    });

    test("the sound belongs to where it was opened", async () => {
      await phone.pair("#media");
      const { page } = phone;
      await button("Sound: Speakers").click();
      await page.getByRole("heading", { name: "Sound" }).waitFor();
      await button("Back").click();
      await page.getByRole("heading", { name: "Media" }).waitFor();
      await button("Back").click();
      await phone.row("Sound").click();
      await page.getByRole("heading", { name: "Sound" }).waitFor();
      await button("Back").click();
      await page.getByRole("heading", { name: "Remotes" }).waitFor();
    });

    test("the keyboard leads back to the mouse or the remote that it was opened from", async () => {
      await phone.pair("#mouse");
      const { page } = phone;
      await button("Keyboard").click();
      await page.getByRole("heading", { name: "Keyboard" }).waitFor();
      await button("Back").click();
      await page.getByRole("heading", { name: "Mouse" }).waitFor();
      await button("Back").click();
      await phone.row("Browser").click();
      await button("Keyboard").click();
      await page.getByRole("heading", { name: "Keyboard" }).waitFor();
      await button("Back").click();
      await page.getByRole("heading", { name: "Browser" }).waitFor();
      // This remote has a button of that name itself.
      await page.locator(".bar").getByRole("button", { name: "Back" }).click();
      await phone.row("Keyboard").click();
      await button("Back").click();
      await page.getByRole("heading", { name: "Remotes" }).waitFor();
    });

    test("the widest button is the one to find without looking", async () => {
      await phone.pair("#remote/slides");
      const size = async (name: string) => (await button(name).boundingBox())!;
      await button("Next").waitFor();
      assert.equal(await phone.page.locator(".control.main").innerText(), "Next");
      const [next, previous, end] = [await size("Next"), await size("Previous"), await size("End")];
      assert.ok(next.width > previous.width * 2 && next.height > end.height);
      assert.ok(end.x + end.width < next.x + 30 && end.y + end.height <= next.y);

      await phone.page.setViewportSize({ width: 360, height: 800 });
      await phone.page.evaluate(() => (document.documentElement.style.fontSize = "200%"));
      assert.ok((await size("Next")).width >= (await size("Previous")).width);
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
      await button("Back").click();
      await page.getByRole("heading", { name: "Remotes" }).waitFor();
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

      const pull = async (way: number) => {
        const { x, y, width } = (await button("More buttons").boundingBox())!;
        await page.mouse.move(x + width / 2, y + 10);
        await page.mouse.down();
        await page.mouse.move(x + width / 2, y + 10 + way, { steps: 4 });
        await page.mouse.up();
      };
      await pull(80);
      await button("Larger").waitFor();
      await pull(-80);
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

    test("a generic remote is kept aside, unless it is a favourite or looked for", async () => {
      phone.agent.world.extra = ["browser", "magnifier"];
      await phone.page.addInitScript(() => localStorage.setItem("starred", JSON.stringify(["magnifier"])));
      await phone.pair();
      const { page } = phone;
      await phone.row("Magnifier").waitFor();
      assert.equal(await phone.row("Browser").isVisible(), false);
      await page.getByText("More remotes").click();
      await phone.row("Browser").waitFor();
      await page.getByRole("searchbox").fill("brow");
      await phone.row("Browser").waitFor();
      assert.equal(await page.getByText("More remotes").count(), 0);
    });

    test("the keyboard of a remote asks for its window, and says once that it is not running", async () => {
      await phone.pair("#remote/browser");
      await button("Keyboard").click();
      await phone.asked((log) => log.some((r) => r.type === "remotes.aim" && r.remote === "browser"), "the window");

      phone.agent.refuses.set("remotes.aim", "not_found");
      await phone.page.goto(`${phone.address}/#remote/browser`);
      await button("Keyboard").click();
      await phone.page.getByText("The program is not running.").waitFor();
      await button("Keyboard").waitFor();
      assert.equal(await phone.page.getByText("The program is not running.").count(), 1);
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
