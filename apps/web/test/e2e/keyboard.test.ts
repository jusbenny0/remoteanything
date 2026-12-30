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
      await phone.row("Keyboard").click();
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

    test("on a slow computer nothing overflows, however fast it is written", async () => {
      const { agent, page } = phone;
      await page.keyboard.type("abc");
      await typed("abc");
      agent.delay = 25;
      const text = "abcdefghij".repeat(90);
      const field = page.getByRole("textbox");
      // Letter by letter, and now and then a word that is written anew.
      await field.evaluate((area: HTMLTextAreaElement, text) => {
        const put = (value: string) => {
          area.value = value;
          area.dispatchEvent(new Event("input", { bubbles: true }));
        };
        const before = area.value;
        for (let end = 1; end <= text.length; end++) {
          if (end % 5 === 0) put(`${before}${text.slice(0, end - 5)}XXXXX`);
          put(before + text.slice(0, end));
        }
      }, text);
      agent.log.length = 0;
      await page.waitForTimeout(500);
      assert.equal(await page.locator(".stranded").count(), 0);
      agent.delay = 0;
      await typed(`abc${text}`);
      assert.equal(await page.locator(".stranded").count(), 0);
    });

    test("nine hundred letters one after another arrive on a slow computer", async () => {
      const { agent, page } = phone;
      await page.keyboard.type("abc");
      await typed("abc");
      agent.delay = 40;
      const text = "abcdefghij".repeat(90);
      await page.keyboard.type(text);
      agent.delay = 5;
      await typed(`abc${text}`);
      assert.equal(await page.locator(".stranded").count(), 0);
    });

    test("nothing gets stuck when many letters on their way are refused", async () => {
      const { agent, page } = phone;
      const { world } = agent;
      await page.keyboard.type("abc");
      await typed("abc");
      let go = () => {};
      agent.hold = new Promise((resolve) => (go = resolve));
      const text = "defghijklmnop".repeat(6);
      await page.keyboard.type(text);
      await key("Esc").click();
      // Somebody has changed the layout meanwhile.
      world.unwritable = /./;
      const start = Date.now();
      go();
      await phone.asked((log) => log.some((r) => r.type === "key.event" && r.key === "esc"), "the key behind it");
      assert.equal(world.typed, `abc${text}`);
      assert.ok(Date.now() - start < 2_000, "what was refused goes in at once");
      await phone.asked(() => world.computer.clipboard.text === "Meet at the station at 8:05", "what was copied before");
      assert.equal(await page.locator(".stranded").count(), 0);
    });

    for (const lag of [0, 120]) test(`keys between letters stay where they were pressed once some were refused, ${lag} ms away`, async () => {
      const { agent, page } = phone;
      const { world } = agent;
      const perform = world.perform.bind(world);
      const marks: Record<string, string> = { left: "<", tab: ">", "ctrl+b": "|" };
      world.perform = (request) => {
        const isKey = (request.type === "key.event" && request.action !== "up") || request.type === "key.combo";
        const mark = isKey && marks[request.type === "key.event" ? request.key : request.keys];
        const answer = perform(request);
        if (mark) world.typed += mark;
        return answer;
      };
      await page.keyboard.type("abc");
      await typed("abc");
      agent.lag = lag;
      const write = async () => {
        await page.keyboard.type("defg");
        await page.keyboard.press("Enter");
        await page.keyboard.type("hijk");
        await page.keyboard.press("Backspace");
        await page.keyboard.type("lm");
        await key("Tab").click();
        await page.keyboard.type("no");
        await page.keyboard.press("Control+KeyB");
        await page.keyboard.type("pq");
      };
      await write();
      const line = "defg\nhijlm>no|pq";
      await typed(`abc${line}`);
      world.unwritable = /./;
      await page.keyboard.type("r");
      await page.waitForTimeout(lag + 20);
      await write();
      // Every piece between two keys takes its own way through the clipboard.
      const whole = `abc${line}r${line}`;
      for (let i = 0; i < 400 && world.typed.length < whole.length; i++) await page.waitForTimeout(20);
      await page.waitForTimeout(600);
      assert.equal(world.typed, whole);
      assert.equal(await page.locator(".stranded").count(), 0);
    });

    test("refused letters are neither lost nor written twice when the connection ends", async () => {
      const { agent, page } = phone;
      const { world } = agent;
      await page.keyboard.type("abc");
      await typed("abc");
      let go = () => {};
      agent.hold = new Promise((resolve) => (go = resolve));
      const text = "defghijklmnop".repeat(3);
      await page.keyboard.type(text);
      world.unwritable = /./;
      agent.ignores.add("clipboard.set");
      go();
      await phone.asked((log) => log.some((r) => r.type === "clipboard.get"), "the clipboard");
      await page.waitForTimeout(100);
      agent.disconnect();
      agent.ignores.clear();
      const send = key("Send");
      await send.waitFor();
      assert.equal(world.typed, "abc");
      assert.ok((await page.locator(".stranded").innerText()).includes(text));
      await page.waitForTimeout(1_000);
      await send.click();
      await typed(`abc${text}`);
      await page.waitForTimeout(600);
      assert.equal(world.typed, `abc${text}`);
      assert.equal(await page.locator(".stranded").count(), 0);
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
      assert.equal(log().join(" ").replace("j k", "jk"), "h i esc down esc up jk ctrl+s");
      assert.deepEqual(agent.world.heldAtEnd, []);
    });

    test("neither a tap nor a drag waits for text without an answer", async () => {
      const { agent, page } = phone;
      agent.ignores.add("text.type");
      await page.keyboard.type("hi");
      const pad = (await page.getByRole("application").boundingBox())!;
      const [x, y] = [pad.x + pad.width / 2, pad.y + pad.height / 2];
      const buttons = () => agent.log.flatMap((r) => (r.type === "pointer.button" ? [r.action] : []));
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.up();
      // The tap is certain once it could no longer become a double tap.
      await page.waitForTimeout(500);
      assert.deepEqual(buttons(), ["click"]);
      await page.mouse.down();
      await page.waitForTimeout(700);
      await page.mouse.move(x + 60, y, { steps: 5 });
      await page.mouse.up();
      await page.waitForTimeout(100);
      assert.deepEqual(buttons().slice(-2), ["down", "up"]);
    });

    test("keys do not wait for the answer to letters that the computer types", async () => {
      const { agent, page } = phone;
      await page.keyboard.type("abc");
      await typed("abc");
      agent.ignores.add("text.type");
      await page.keyboard.type("de");
      await page.keyboard.press("Backspace");
      await key("Esc").click();
      await page.keyboard.press("Control+KeyS");
      await page.waitForTimeout(200);
      const keys = agent.log.flatMap((r) => (r.type === "key.event" ? [r.key] : r.type === "key.combo" ? [r.keys] : []));
      assert.deepEqual([...new Set(keys)], ["backspace", "esc", "ctrl+s"]);
    });

    test("a key waits while the computer types a long text over a selection", async () => {
      const { agent, page } = phone;
      await page.keyboard.type("abcd");
      await typed("abcd");
      agent.typing = 6;
      const text = "word ".repeat(50);
      await page.getByRole("textbox").evaluate((field: HTMLTextAreaElement) => field.setSelectionRange(field.value.length - 2, field.value.length));
      await page.keyboard.insertText(text);
      await page.waitForTimeout(150);
      await page.keyboard.press("Enter");
      await typed(`ab${text}\n`);
      assert.equal(await page.getByText("Did not arrive").count(), 0);
    });

    test("a key waits longer for a computer that is far away", async () => {
      const { agent, page } = phone;
      agent.lag = 1_500;
      agent.disconnect();
      await page.getByText("studio does not answer").waitFor({ timeout: 2_000 }).catch(() => {});
      await page.waitForTimeout(6_000);
      await page.keyboard.type("hi");
      await page.keyboard.press("Enter");
      await page.waitForTimeout(3_500);
      assert.equal(agent.world.typed, "hi\n");
      assert.equal(await page.getByText("Did not arrive").count(), 0);
    });

    test("a key behind text without an answer is given up soon and never pressed late", async () => {
      const { agent, page } = phone;
      let answer = () => {};
      agent.hold = new Promise((resolve) => (answer = resolve));
      await page.keyboard.type("hi");
      await page.keyboard.press("Enter");
      await key("Tab").click();
      await page.keyboard.press("Control+KeyS");
      await page.getByText("Did not arrive", { exact: true }).waitFor({ timeout: 1_900 });
      answer();
      await typed("hi");
      await page.waitForTimeout(500);
      assert.equal(agent.world.typed, "hi");
      assert.ok(!agent.log.some((r) => r.type === "key.event" || r.type === "key.combo"), "a late key");
      // The line that did not end is still in the field.
      await key("Send").click();
      await typed("hi\n");
      await key("Tab").click();
      await phone.asked((log) => log.some((r) => r.type === "key.event" && r.key === "tab" && r.action === "up"), "the next key");
      assert.deepEqual(agent.world.heldAtEnd, []);
    });

    test("a key that waits is not left down when the connection ends", async () => {
      const { agent, page } = phone;
      agent.ignores.add("text.type");
      await page.keyboard.type("hi");
      await key("Esc").hover();
      await page.mouse.down();
      agent.disconnect();
      agent.ignores.clear();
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

    test("on a slow network letters do not wait for each other, not even after a new connection", async () => {
      const { agent, page } = phone;
      agent.lag = 300;
      const text = "Dobrý den, příště přijdu dřív. ";
      for (const [count, limit] of [[1, 3_000], [2, 900]] as const) {
        const start = Date.now();
        await page.keyboard.type(text);
        await typed(text.repeat(count));
        assert.ok(Date.now() - start < limit, `${Date.now() - start} ms`);
        if (count === 2) break;
        // What was typed has to be confirmed, or it would be offered again.
        await page.waitForTimeout(400);
        agent.disconnect();
        await page.locator(".keyboard").waitFor();
        await page.waitForTimeout(2_500);
      }
    });

    for (const end of ["the connection ends", "an answer does not come"]) test(`of a long text only what is missing is sent again when ${end}`, async () => {
      const { agent, page } = phone;
      await page.clock.install();
      const text = "Slovo za slovem. ".repeat(90).slice(0, 1_500);
      const perform = agent.world.perform.bind(agent.world);
      agent.world.perform = (request) => {
        const answer = perform(request);
        if (agent.world.typed.length === 600) agent.ignores.add("text.type");
        return answer;
      };
      await page.getByRole("textbox").fill(text);
      await phone.asked(() => agent.world.typed.length === 600, "the first parts");
      await page.waitForTimeout(200);
      agent.world.perform = perform;
      agent.ignores.clear();
      if (end === "the connection ends") agent.disconnect();
      else await page.clock.fastForward(15_000);
      const send = page.getByRole("button", { name: "Send", exact: true });
      await send.waitFor();
      await page.waitForTimeout(200);
      assert.equal(agent.world.typed.length, 600);
      await send.click();
      await typed(text);
    });

    test("without the clipboard nothing overtakes a refused character", async () => {
      const { agent, page } = phone;
      agent.features = agent.features.filter((feature) => feature !== "clipboard");
      agent.disconnect();
      await page.waitForTimeout(1_000);
      agent.world.unwritable = /ř/;
      agent.lag = 200;
      await page.keyboard.type("přes");
      await page.keyboard.press("Enter");
      await key("Tab").click();
      await page.getByText("does not have this character").waitFor();
      await page.waitForTimeout(500);
      assert.equal(agent.world.typed, "p");
      assert.ok(!agent.log.some((r) => r.type === "key.event"), "a key behind the text");
      agent.world.unwritable = null;
      await page.getByRole("button", { name: "Send", exact: true }).click();
      await typed("přes\n");
    });

    test("a key is let go at once though text before that has no answer", async () => {
      const { agent, page } = phone;
      await key("Esc").hover();
      await page.mouse.down();
      await phone.asked((log) => log.some((r) => r.type === "key.event" && r.action === "down"), "the key");
      agent.ignores.add("text.type");
      await page.keyboard.type("ab");
      await page.mouse.up();
      await phone.asked((log) => log.some((r) => r.type === "key.event" && r.action === "up"), "letting go");
    });

    test("what was copied is there again though the computer was back at once", async () => {
      const { agent, page } = phone;
      const { world } = agent;
      const before = world.computer.clipboard.text;
      world.unwritable = /🙂/;
      const perform = world.perform.bind(world);
      world.perform = (request) => {
        const answer = perform(request);
        if (request.type === "key.combo") setTimeout(() => agent.disconnect(), 20);
        return answer;
      };
      await page.keyboard.type("🙂");
      await typed("🙂");
      await phone.asked(() => world.computer.clipboard.text === before, "what was copied before");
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
