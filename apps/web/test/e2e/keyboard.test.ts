import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser, CDPSession } from "playwright-core";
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
      await phone.pair();
      await phone.page.getByRole("button", { name: "Keyboard" }).click();
    });
    afterEach(async () => {
      await phone.close();
      assert.deepEqual(phone.problems, []);
    });

    const typed = (text: string) => phone.asked(() => phone.agent.world.typed === text, `typed ${text}`);
    const key = (name: string) => phone.page.getByRole("button", { name, exact: true });

    test("writes at once, without touching the field first", async () => {
      await phone.page.keyboard.type("Ahoj");
      await typed("Ahoj");
      await phone.page.keyboard.press("Backspace");
      await phone.page.keyboard.press("Enter");
      await typed("Aho\n");
      for (let i = 0; i < 3; i++) await phone.page.keyboard.press("Backspace");
      await typed("A");
    });

    test("a long text arrives whole", async () => {
      const text = "Příliš žluťoučký kůň úpěl ďábelské ódy. ".repeat(20);
      await phone.page.getByRole("textbox").fill(text);
      await typed(text);
      await phone.page.getByRole("textbox").evaluate((field: HTMLTextAreaElement) => {
        field.value = "\u200b";
        field.dispatchEvent(new Event("input", { bubbles: true }));
      });
      await typed("");
    });

    test("a modifier waits for the next key", async () => {
      const color = (name: string) => key(name).evaluate((node) => getComputedStyle(node).backgroundColor);
      assert.equal(await color("Ctrl"), await color("Esc"));
      await key("Ctrl").click();
      assert.equal(await key("Ctrl").getAttribute("aria-pressed"), "true");
      assert.notEqual(await color("Ctrl"), await color("Esc"));
      assert.equal(await color("Alt"), await color("Esc"));
      await phone.page.keyboard.type("c");
      await phone.asked((log) => log.some((r) => r.type === "key.combo" && r.keys === "ctrl+c"), "the shortcut");
      assert.equal(await key("Ctrl").getAttribute("aria-pressed"), "false");
      await phone.page.keyboard.type("c");
      await typed("c");
    });

    test("keys of a real keyboard go through", async () => {
      await phone.page.keyboard.press("Control+Shift+KeyT");
      await phone.page.keyboard.press("ArrowUp");
      await phone.asked((log) => log.length >= 2, "two shortcuts");
      assert.deepEqual(phone.agent.log.map((r) => r.type === "key.combo" && r.keys), ["ctrl+shift+t", "up"]);
    });

    test("the room above points without closing the keyboard", async () => {
      await phone.page.keyboard.type("a");
      await phone.page.getByRole("application").tap();
      await phone.asked((log) => log.some((r) => r.type === "pointer.button"), "a click");
      await phone.page.keyboard.type("b");
      await typed("ab");
    });

    test("the whole keyboard types, and is still there after a reload", async () => {
      await key("Whole keyboard").click();
      await key("h").click();
      await key("Shift").click();
      await key("!").click();
      await typed("!");
      assert.deepEqual(phone.agent.log[0], { type: "key.event", key: "h", action: "down" });
      assert.deepEqual(phone.agent.log[1], { type: "key.event", key: "h", action: "up" });
      await phone.page.reload();
      await key("F12").waitFor();
    });

    test("says when the computer has no key for a character", async () => {
      phone.agent.world.unwritable = /😀/;
      phone.agent.refuses.set("clipboard.get", "unavailable");
      await phone.page.keyboard.type("a");
      await phone.page.getByRole("textbox").fill("\u200ba😀");
      await phone.page.getByText("does not have this character").waitFor();
      await phone.page.keyboard.press("Backspace");
      await phone.page.keyboard.type("b");
      await typed("ab");
    });

    test("characters that go through the clipboard stay whole and in order", async () => {
      const { world } = phone.agent;
      const copied = world.computer.clipboard.text;
      world.unwritable = /[^\u0000-\u024f]/;
      // Until something is refused, nothing says what this computer cannot type.
      await phone.page.keyboard.type("日本");
      await phone.page.keyboard.type("語 🙂žab");
      await typed("日本語 🙂žab");
      await phone.asked(() => world.computer.clipboard.text === copied, "what was copied before");
      await phone.page.keyboard.type("語c");
      await typed("日本語 🙂žab語c");
    });

    test("drawn keys and shortcuts do not overtake the text before them", async () => {
      const { agent, page } = phone;
      agent.delay = 60;
      const log = () => agent.log.flatMap((r) => (r.type === "text.type" ? [r.text] : r.type === "key.event" ? [`${r.key} ${r.action}`] : r.type === "key.combo" ? [r.keys] : []));
      await page.keyboard.type("hi");
      await key("Esc").click();
      await page.keyboard.type("jk");
      await page.keyboard.press("Control+KeyS");
      await phone.asked(() => log().includes("ctrl+s"), "the shortcut");
      assert.deepEqual(log(), ["h", "i", "esc down", "esc up", "j", "k", "ctrl+s"]);
      assert.deepEqual(agent.world.heldAtEnd, []);
    });

    test("a tap waits for the text before it, the pointer does not", async () => {
      const { agent, page } = phone;
      agent.delay = 80;
      await page.keyboard.type("hi");
      const pad = (await page.getByRole("application").boundingBox())!;
      const [x, y] = [pad.x + pad.width / 2, pad.y + pad.height / 2];
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.up();
      await page.mouse.down();
      await page.mouse.move(x + 30, y, { steps: 5 });
      await page.mouse.up();
      await phone.asked((log) => log.some((r) => r.type === "pointer.button"), "the tap");
      const types = agent.log.map((r) => (r.type === "text.type" ? r.text : r.type));
      assert.ok(types.indexOf("i") < types.indexOf("pointer.button"), String(types));
      assert.ok(types.indexOf("pointer.move") < types.indexOf("pointer.button"), String(types));
      assert.ok(types.indexOf("pointer.move") >= 0);
    });

    test("a key that waits is not left down when the connection ends", async () => {
      const { agent, page } = phone;
      agent.delay = 60;
      await page.keyboard.type("hi");
      await key("Esc").hover();
      await page.mouse.down();
      agent.disconnect();
      await page.waitForTimeout(700);
      await page.mouse.up();
      await key("Tab").click();
      await phone.asked((log) => log.some((r) => r.type === "key.event" && r.key === "tab" && r.action === "up"), "the next key");
      assert.ok(!agent.log.some((r) => r.type === "key.event" && r.key === "esc" && r.action === "down"));
      assert.deepEqual(agent.world.heldAtEnd, []);
    });

    test("what was copied is there again though pasting failed or the connection ended", async () => {
      const { world } = phone.agent;
      const before = world.computer.clipboard.text;
      world.unwritable = /🙂/;
      phone.agent.refuses.set("key.combo", "failed");
      await phone.page.keyboard.type("🙂");
      await phone.asked((log) => log.filter((r) => r.type === "clipboard.set").length === 2, "both changes");
      assert.equal(world.computer.clipboard.text, before);
      phone.agent.refuses.clear();
      phone.agent.ignores.add("key.combo");
      await phone.page.getByRole("button", { name: "Send", exact: true }).click();
      await phone.asked(() => world.computer.clipboard.text === "🙂", "the picture");
      phone.agent.disconnect();
      await phone.asked(() => world.computer.clipboard.text === before, "what was copied before");
    });

    test("a clipboard without text is left alone if keys can write it", async () => {
      phone.agent.world.computer.clipboard = {};
      await phone.page.keyboard.type("🙂");
      await typed("🙂");
      assert.ok(!phone.agent.log.some((r) => r.type === "clipboard.set"));
    });

    if (engine === "chromium") {
      describe("the keyboard of a phone", () => {
        let ime: CDPSession;
        beforeEach(async () => {
          ime = await phone.page.context().newCDPSession(phone.page);
        });
        const compose = (text: string) =>
          ime.send("Input.imeSetComposition", { text, selectionStart: text.length, selectionEnd: text.length });
        const commit = (text: string) => ime.send("Input.insertText", { text });

        test("letters appear while the word is still being composed", async () => {
          await compose("p");
          await compose("pr");
          await typed("pr");
          await compose("prilis");
          await typed("prilis");
        });

        test("autocorrect replaces the word when it is finished", async () => {
          await compose("prilis");
          await commit("příliš");
          await commit(" ");
          await typed("příliš ");
          await compose("zlu");
          await commit("žluťoučký");
          await typed("příliš žluťoučký");
        });

        test("a composition can shrink to nothing", async () => {
          await commit("ano ");
          await compose("ne");
          await compose("");
          await typed("ano ");
          await phone.page.keyboard.press("Backspace");
          await typed("ano");
        });

        test("a shortcut while composing leaves nothing behind", async () => {
          await key("Ctrl").click();
          await compose("b");
          await phone.asked((log) => log.some((r) => r.type === "key.combo" && r.keys === "ctrl+b"), "the shortcut");
          await commit("ano");
          await typed("ano");
        });
      });

      test("a held modifier is held on the computer", async () => {
        const at = async (name: string): Promise<[number, number]> => {
          const box = (await key(name).boundingBox())!;
          return [box.x + box.width / 2, box.y + box.height / 2];
        };
        const [alt, tab] = [await at("Alt"), await at("Tab")];
        await phone.touch("touchStart", alt);
        await phone.touch("touchStart", alt, tab);
        // This tool can only lift all fingers at once.
        await phone.touch("touchEnd");
        await phone.asked((log) => log.length >= 4, "alt and tab");
        const did = phone.agent.log.map((r) => (r.type === "key.event" ? `${r.key} ${r.action}` : r.type));
        assert.deepEqual(did, ["alt down", "tab down", "alt up", "tab up"]);
      });
    }
  });
}
