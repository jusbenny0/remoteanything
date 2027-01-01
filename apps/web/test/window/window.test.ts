// Run by tests/window.sh.
import assert from "node:assert/strict";
import type { ChildProcess } from "node:child_process";
import { execFileSync, spawn } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, afterEach, before, test } from "node:test";
import * as jsqr from "jsqr";
import type { Browser, Page } from "playwright-core";
import { chromium } from "playwright-core";
import { PNG } from "pngjs";

const BIN = process.env["BIN"] ?? "";
const PICTURES = process.env["PICTURES"];
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(what: () => boolean | Promise<boolean>, hint: string, ms = 10_000): Promise<void> {
  for (const end = Date.now() + ms; Date.now() < end; await wait(50)) if (await what()) return;
  throw new Error(`waited in vain: ${hint}`);
}

/** A program and what it has written until now. */
class Program {
  out = "";
  readonly child: ChildProcess;
  constructor(name: string, args: string[], env: NodeJS.ProcessEnv = {}) {
    this.child = spawn(name, args, { env: { ...process.env, ...env } });
    for (const stream of [this.child.stdout, this.child.stderr]) stream?.on("data", (data) => (this.out += data));
  }
  get ended(): boolean {
    return this.child.exitCode !== null || this.child.signalCode !== null;
  }
  async stop(): Promise<void> {
    this.child.kill();
    await until(() => this.ended, "the end of a program");
  }
}

/** A computer with nothing but the agent, and stand-ins for the system. */
class Computer {
  readonly dir = mkdtempSync(join(tmpdir(), "ra-window-"));
  readonly root = join(this.dir, "root");
  readonly bin = join(this.dir, "bin");
  readonly env: NodeJS.ProcessEnv;
  programs: Program[] = [];
  window?: Program;

  constructor(language: string, plan?: string) {
    mkdirSync(this.bin);
    mkdirSync(join(this.root, "config"), { recursive: true });
    for (const name of ["remoteanything", "ractl"]) copyFileSync(join(BIN, name), join(this.bin, name));
    writeFileSync(join(this.root, "config/config.toml"), 'name = "studio"\nport = 29797\ninterfaces = ["home0"]\ndiscovery = "off"\npower_dry_run = true\n');
    this.#script("systemctl", `echo "$*" >>"${this.dir}/systemctl"\ncase "$*" in *remoteanything.service*) nohup "${BIN}/remoteanythingd" --root "${this.root}" >/dev/null 2>&1 & echo $! >"${this.dir}/agent" ;; esac`);
    if (plan !== undefined) {
      this.#script("remoteanything-setup", `echo "$*" >>"${this.dir}/setup"\n[ "$1" != --plan ] || { cat "${this.dir}/plan"; exit; }\n[ ! -e "${this.dir}/refused" ] || { echo "remoteanything-setup: no password" >&2; exit 1; }\n[ ! -e "${this.dir}/broken" ] || { rm "${this.dir}/broken"; mv "${this.root}/config/config.toml" "${this.dir}/config.toml"; mkdir "${this.root}/config/config.toml"; }\necho "11-aa Home" >"${this.root}/config/home-networks"`);
      this.plan(plan);
    }
    // No session bus: a notification falls back to opening the window.
    this.env = { PATH: `${this.bin}:${process.env["PATH"]}`, LC_ALL: language, LANG: language, DBUS_SESSION_BUS_ADDRESS: "unix:path=/nowhere" };
  }

  #script(name: string, text: string): void {
    writeFileSync(join(this.bin, name), `#!/bin/sh\n${text}\n`);
    chmodSync(join(this.bin, name), 0o755);
  }
  tailscale(status: object): void {
    this.#script("tailscale", `echo '${JSON.stringify(status)}'`);
  }
  plan(text: string): void {
    writeFileSync(join(this.dir, "plan"), text);
  }
  read(name: string): string {
    return existsSync(join(this.dir, name)) ? readFileSync(join(this.dir, name), "utf8") : "";
  }
  start(name: string, args: string[]): Program {
    const program = new Program(name, args, this.env);
    this.programs.push(program);
    return program;
  }
  ctl(...args: string[]): string {
    return execFileSync(join(BIN, "ractl"), ["--root", this.root, ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  }
  async agent(): Promise<Program> {
    const agent = this.start(join(BIN, "remoteanythingd"), ["--root", this.root]);
    await until(() => agent.out.includes("192.168.50.1"), "the agent");
    return agent;
  }
  open(...args: string[]): Program {
    this.window = this.start(join(this.bin, "remoteanything"), ["--root", this.root, "--print", ...args]);
    return this.window;
  }
  /** The newest address the window gave out. */
  async address(count = 1): Promise<string> {
    const all = () => this.window?.out.match(/http:\S+/g) ?? [];
    await until(() => all().length >= count, `address ${count}`);
    return all()[count - 1] ?? "";
  }
  phone(uri: string, name: string): Program {
    return this.start(join(BIN, "ractl"), ["client", "--state", join(this.dir, name), "pair", uri, "--name", name]);
  }
  async end(): Promise<void> {
    for (const program of this.programs) program.child.kill();
    if (this.read("agent")) try { process.kill(Number(this.read("agent"))); } catch {}
    await wait(100);
    rmSync(this.dir, { recursive: true, force: true });
  }
}

let browser: Browser;
let computer: Computer;
let pages: Page[] = [];
before(async () => { browser = await chromium.launch({ executablePath: process.env["CHROMIUM"] ?? "/usr/bin/chromium" }); });
after(() => browser.close());
afterEach(async () => {
  for (const page of pages.splice(0)) if (!page.isClosed()) await page.context().close();
  await computer.end();
});

async function page(address: string, options: Parameters<Browser["newContext"]>[0] = {}): Promise<Page> {
  const context = await browser.newContext({ viewport: { width: 440, height: 760 }, deviceScaleFactor: 2, ...options });
  const page = await context.newPage();
  page.on("pageerror", (e) => assert.fail(e));
  page.on("console", (m) => m.type() === "error" && assert.fail(m.text()));
  pages.push(page);
  await page.goto(address);
  return page;
}

/** Reads the code from the picture, like a phone does. */
async function scan(page: Page): Promise<string> {
  const { width, height, data } = PNG.sync.read(await page.locator(".code").screenshot());
  return jsqr.default(new Uint8ClampedArray(data), width, height)?.data ?? assert.fail("the code cannot be read");
}

const title = (page: Page, name: string) => page.getByRole("heading", { level: 1, name, exact: true }).waitFor();
const press = (page: Page, name: string) => page.getByRole("button", { name, exact: true }).click();
const number = async (page: Page) => (await page.locator(".number").innerText()).replace(/\D/g, "");

/** Both themes, and that nothing is wider than the window, also with large text. */
async function look(page: Page, name: string, fullPage = false): Promise<void> {
  const size = page.viewportSize();
  for (const [width, font] of [[320, "100%"], [320, "200%"]] as const) {
    await page.setViewportSize({ width, height: 700 });
    await page.evaluate((f) => (document.documentElement.style.fontSize = f), font);
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), `${name} at ${width} px, text ${font}`);
  }
  await page.evaluate(() => document.documentElement.removeAttribute("style"));
  if (size) await page.setViewportSize(size);
  if (!PICTURES) return;
  await wait(800);
  for (const [theme, ending] of [["dark", "tmavy"], ["light", "svetly"]] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await page.screenshot({ path: join(PICTURES, `${name}-${ending}.png`), fullPage });
  }
}

test("a phone is connected, found again and removed", async () => {
  computer = new Computer("cs_CZ.UTF-8");
  await computer.agent();
  const window = computer.open();
  const p = await page(await computer.address());
  await title(p, "Připoj telefon");
  assert.equal(await p.evaluate(() => location.hash + document.documentElement.lang), "cs", "the secret left the address");
  await look(p, "2-kod");

  const phone = computer.phone(await scan(p), "Pixel 8");
  await title(p, "„Pixel 8“ se chce připojit");
  assert.ok(phone.out.includes(await number(p)), "both show the same number");
  const allow = p.getByRole("button", { name: "Povolit", exact: true });
  assert.ok(await allow.isDisabled(), "a press meant for the page before does not count");
  assert.equal(await p.evaluate(() => document.activeElement?.tagName), "H1", "Enter answers nothing");
  await p.keyboard.press("Enter");
  const sensitive = p.getByRole("checkbox", { name: "Povolit i soubory, schránku, obrazovku a světla" });
  assert.equal(await sensitive.isChecked(), false);
  assert.equal(await p.getByRole("checkbox", { name: "Přidat další tlačítka pro tvoje aplikace" }).isChecked(), true);
  await look(p, "3-schvaleni");
  await allow.click();
  await title(p, "„Pixel 8“ je připojený");
  await look(p, "4-sparovano");
  await until(() => phone.ended, "the phone");
  assert.match(phone.out, /paired with "studio"/);
  assert.doesNotMatch(computer.ctl("devices"), /files|clipboard|screen/);

  await press(p, "Hotovo");
  await title(p, "studio");
  // The second one may do more, and nobody is asked about remotes again.
  await press(p, "Připojit telefon");
  computer.phone(await scan(p), "Tablet v kuchyni");
  await title(p, "„Tablet v kuchyni“ se chce připojit");
  assert.equal(await p.getByRole("checkbox").count(), 1);
  await p.getByRole("checkbox").check();
  await press(p, "Povolit");
  await title(p, "„Tablet v kuchyni“ je připojený");
  assert.match(computer.ctl("devices"), /Tablet.*files/);
  await press(p, "Hotovo");
  await look(p, "5-prehled");

  // What a phone may do is changed at the computer, at once.
  const more = (name: string) => p.locator("summary", { hasText: name }).click();
  const files = p.getByRole("checkbox", { name: "Soubory" });
  await more("Pixel 8");
  assert.equal(await files.isChecked(), false);
  assert.equal(await p.getByRole("checkbox", { name: "Myš a klávesnice" }).isChecked(), true);
  // The sensitive ones come after the others, below a heading, and say what they give.
  const order = await p.locator("details[open] :is(input, h2)").evaluateAll((all) => all.map((e) => (e.tagName === "H2" ? "—" : e.id.split("-")[0])));
  assert.equal(order.join(" "), "input media audio power launch windows processes wake — files clipboard screen lights command http edit links update");
  assert.equal(await p.locator("details[open] label small").count(), 12, "a sentence for three of the usual ones and each sensitive one");
  await p.locator("details[open]").getByText("může na počítači udělat totéž co člověk u něj, tedy i změnit práva").waitFor();
  await look(p, "10-prava");
  // A sensitive one is only given after a second press in the same row.
  const give = p.getByRole("button", { name: "Povolit: Soubory" });
  await files.press("Space");
  await give.waitFor();
  assert.equal(await p.evaluate(() => document.activeElement?.textContent), "Zrušit", "Enter gives nothing");
  await look(p, "11-prava-potvrzeni", true);
  // A change of another phone draws the list again, and the question stays.
  computer.ctl("allow", computer.ctl("devices").match(/^(\S+)  Tablet/m)?.[1] ?? "", "screen");
  await wait(2500);
  assert.ok(await give.isVisible());
  await p.getByRole("button", { name: "Zrušit: Soubory" }).click();
  await files.waitFor();
  assert.equal(await files.isChecked(), false);
  assert.doesNotMatch(computer.ctl("devices"), /Pixel.*files/, "ticking alone gives nothing");
  await files.click();
  await give.click();
  await until(() => /Pixel.*files/.test(computer.ctl("devices")), "the permission");
  assert.doesNotMatch(computer.ctl("devices"), /Pixel.*(clipboard|screen)/, "only that one");
  await p.getByRole("checkbox", { name: "Myš a klávesnice" }).press("Space");
  await until(() => !/Pixel.*input/.test(computer.ctl("devices")), "the permission to go");
  assert.match(computer.ctl("devices"), /Tablet.*input/, "the other phone keeps its own");
  await wait(300);
  assert.ok((await files.isChecked()) && (await files.isVisible()), "the list stays open and tells what holds");
  assert.match(await p.evaluate(() => document.activeElement?.id ?? ""), /^input-/, "so does the focus");
  // Changed elsewhere.
  computer.ctl("deny", computer.ctl("devices").match(/^(\S+)  Pixel/m)?.[1] ?? "", "files");
  await until(async () => !(await files.isChecked()), "the change from elsewhere");

  // With the keyboard, and only after a question.
  await p.getByRole("button", { name: "Odebrat Pixel 8" }).press("Enter");
  assert.equal(await p.evaluate(() => document.activeElement?.textContent), "Zrušit");
  await p.keyboard.press("Escape");
  assert.match(computer.ctl("devices"), /Pixel/);
  await p.getByRole("button", { name: "Odebrat Pixel 8" }).click();
  await p.getByRole("dialog", { name: "Odebrat „Pixel 8“?" }).getByRole("button", { name: "Odebrat" }).click();
  await p.getByRole("button", { name: "Odebrat Pixel 8" }).waitFor({ state: "detached" });
  assert.doesNotMatch(computer.ctl("devices"), /Pixel/);

  await p.close();
  await until(() => window.ended, "the window ends with its page");
  assert.equal(window.child.exitCode, 0);
  computer.ctl("devices");
});

test("a refused phone gets nothing, and one that leaves is no longer asked about", async () => {
  computer = new Computer("en_US.UTF-8");
  await computer.agent();
  computer.open();
  const p = await page(await computer.address());
  await title(p, "Connect a phone");
  const uri = await scan(p);
  const first = computer.phone(uri, "Left");
  await title(p, "“Left” wants to connect");
  await first.stop();
  await title(p, "Connect a phone");
  assert.equal(await scan(p), uri, "the code is the same");

  const second = computer.phone(uri, "Stranger");
  await title(p, "“Stranger” wants to connect");
  await press(p, "Refuse");
  await title(p, "studio");
  await until(() => second.ended, "the phone");
  assert.match(second.out, /refused/);
  assert.equal(computer.ctl("devices"), "");
  await p.getByText("No phone is connected yet.").waitFor();
  // The code ended with the answer.
  const third = computer.phone(uri, "Late");
  await until(() => third.ended, "the phone");
  assert.doesNotMatch(third.out, /paired with/);
});

test("cancelling, closing and loading again", async () => {
  computer = new Computer("en_US.UTF-8");
  await computer.agent();
  const window = computer.open();
  const p = await page(await computer.address());
  await title(p, "Connect a phone");
  const uri = await scan(p);
  assert.deepEqual(await p.evaluate(() => [sessionStorage.length, localStorage.length, document.cookie]), [0, 0, ""], "nothing is stored");
  await press(p, "Cancel");
  await title(p, "studio");
  const late = computer.phone(uri, "Late");
  await until(() => late.ended, "the phone");
  assert.doesNotMatch(late.out, /paired with/);

  // Closed while a code is valid: the phone that asks opens the window again.
  await press(p, "Connect a phone");
  const next = await scan(p);
  await p.close();
  await wait(4000);
  assert.ok(!window.ended, "it waits as long as the code is valid");
  const phone = computer.phone(next, "Pixel");
  const again = await page(await computer.address(2));
  await title(again, "“Pixel” wants to connect");
  await press(again, "Allow");
  await title(again, "“Pixel” is connected");
  await until(() => phone.ended, "the phone");

  // The address works once.
  const stolen = await browser.newPage();
  await stolen.goto(await computer.address(2));
  await title(stolen, "This window has ended");
  await stolen.close();

  // A second start shows the first window again, and the page before it ends.
  const second = computer.start(join(computer.bin, "remoteanything"), ["--root", computer.root, "--print", "--pair"]);
  await until(() => second.ended, "the second start");
  assert.equal(second.out, "");
  const newest = await page(await computer.address(3));
  await title(newest, "Connect a phone");
  await until(async () => again.isClosed() || (await again.getByText("This window has ended").count()) > 0, "the page before");
  await newest.reload();
  await title(newest, "This window has ended");
});

const PLAN = "input\tmissing\nfirewall\tfirewalld\nport\t9797\nnetwork\t11-aa\twifi\t-\tunknown\t192.168.1.0/24\tDomácí Wi-Fi\nnetwork\t22-bb\tcable\t-\tunknown\t10.0.0.0/24\tKabel 1\n";

test("the first start sets up the system and starts the agent", async () => {
  computer = new Computer("cs_CZ.UTF-8", PLAN);
  computer.open();
  const p = await page(await computer.address());
  await title(p, "Vyber domácí síť");
  assert.equal(await p.getByRole("checkbox", { checked: true }).count(), 0, "nothing is chosen in advance");
  assert.equal(await p.getByText("Firewall pustí").count(), 0);
  await p.getByRole("checkbox", { name: "Domácí Wi-Fi" }).check();
  const rule = p.getByText("Firewall pustí port 9797, jen z 192.168.1.0/24.");
  await rule.waitFor({ state: "attached" });
  assert.equal(await rule.isVisible(), false, "the technical details start closed");
  await p.getByText("Podrobnosti", { exact: true }).click();
  await rule.waitFor();
  await p.getByText("Podrobnosti", { exact: true }).click();
  await look(p, "1-nastaveni");

  writeFileSync(join(computer.dir, "refused"), "");
  await press(p, "Pokračovat");
  await p.getByRole("alert").getByText("no password").waitFor();
  assert.ok(await p.getByRole("checkbox", { name: "Domácí Wi-Fi" }).isChecked(), "the choice stays");
  assert.equal(computer.read("systemctl"), "", "nothing was started");
  rmSync(join(computer.dir, "refused"));
  computer.plan(PLAN.replace("missing", "ok").replace("-\tunknown", "chosen\topened"));
  await press(p, "Pokračovat");
  await title(p, "Připoj telefon");
  assert.match(computer.read("setup"), /^--graphical --home 11-aa$/m);
  assert.match(computer.read("systemctl"), /enable --now remoteanything.service/);
});

test("an agent that was ended is shown and can be started", async () => {
  computer = new Computer("cs_CZ.UTF-8");
  await computer.agent();
  computer.open();
  const p = await page(await computer.address());
  await title(p, "Připoj telefon");
  await press(p, "Zrušit");
  computer.programs[0]?.child.kill();
  await title(p, "RemoteAnything neběží");
  await look(p, "6-nebezi");
  await press(p, "Spustit");
  await title(p, "studio");
});

test("opening Windows network settings needs a separate confirmation", async () => {
  computer = new Computer("en_US.UTF-8");
  await computer.agent();
  computer.open();
  const p = await page("about:blank");
  await p.addInitScript(() => {
    const parse = JSON.parse;
    JSON.parse = (text: string) => {
      const state = parse(text);
      if (state.running && "pairing" in state) {
        state.pairing = null;
        state.need = "public_network";
      }
      return state;
    };
  });
  const actions: string[] = [];
  await p.route("**/do", async (route) => {
    actions.push(route.request().postDataJSON().do);
    await route.fulfill({ status: 204 });
  });
  await p.goto(await computer.address());
  await title(p, "studio");
  assert.ok(await p.getByRole("button", { name: "Connect a phone" }).isDisabled());
  await press(p, "Settings");
  const question = p.getByRole("dialog", { name: "Are you at home?" });
  assert.equal(await question.locator(":focus").innerText(), "Cancel");
  await press(p, "Cancel");
  assert.deepEqual(actions, []);
  await press(p, "Settings");
  await press(p, "Yes, open settings");
  await until(() => actions.length > 0, "Windows settings request");
  assert.deepEqual(actions, ["open_home_settings"]);
});

test("on Windows another port is told, because the firewall does not let it in", async () => {
  computer = new Computer("en_US.UTF-8");
  await computer.agent();
  computer.open();
  const p = await page("about:blank");
  await p.addInitScript(() => {
    const parse = JSON.parse;
    JSON.parse = (text: string) => {
      const state = parse(text);
      if (state.network) state.network.unopened = 9001;
      return state;
    };
  });
  await p.goto(await computer.address());
  await title(p, "Connect a phone");
  await press(p, "Cancel");
  await press(p, "Network");
  await p.getByText("RemoteAnything uses 9001. Allow that port in the firewall yourself.").waitFor();
});

test("the page about the network", async () => {
  computer = new Computer("cs_CZ.UTF-8", `input\tok\nfirewall\tfirewalld\nport\t29797\nallowed\tyes\nnetwork\t11-aa\twifi\tchosen\topened\t192.168.50.0/24\tDomácí Wi-Fi\nnetwork\t22-bb\tcable\t-\tunknown\t10.0.0.0/24\tKabel 1\naway\t33-cc\twifi\t-\tChata\naway\t44-dd\twifi\t-\tHotel\n`);
  writeFileSync(join(computer.root, "config/home-networks"), "11-aa Domácí Wi-Fi\n");
  await computer.agent();
  computer.open();
  const p = await page(await computer.address());
  await title(p, "Připoj telefon");
  await press(p, "Zrušit");
  await press(p, "Síť");
  await title(p, "Síť");
  assert.ok(await p.getByRole("checkbox", { name: "Domácí Wi-Fi" }).isChecked());
  // What is wrong comes by itself, with a button.
  await p.getByText("Myš a klávesnice nejdou ovládat. Povol to.").waitFor({ timeout: 30_000 });
  assert.ok(await p.getByRole("button", { name: "Opravit" }).isVisible());
  assert.equal(await p.getByRole("checkbox", { name: "Tailscale" }).count(), 0, "what is not installed cannot be on");
  assert.match((await p.getByRole("link", { name: "Nastavit: Tailscale" }).getAttribute("href")) ?? "", /^https:\/\/tailscale\.com\//);
  assert.equal(await p.getByRole("button", { name: "Uložit" }).count(), 0, "nothing to save yet");
  for (const hidden of ["Port", "Všechny soukromé sítě", "Kde počítač poslouchá", "config.toml", "WirePlumber"]) {
    assert.equal(await p.getByText(hidden).first().isVisible(), false, hidden);
  }
  await look(p, "7-sit");

  await p.getByText("Další možnosti").click();
  assert.equal(await p.getByRole("checkbox", { name: "Všechny soukromé sítě" }).isChecked(), false);
  assert.equal(await p.getByRole("checkbox", { name: "Telefony najdou počítač podle jména" }).isChecked(), false);
  await p.getByText("192.168.50.1:29797").waitFor();
  await look(p, "8-sit-dalsi");
  await p.getByText("Další možnosti").click();
  await p.getByRole("checkbox", { name: "Kabel 1" }).check();
  await look(p, "9-sit-zmena");
  await p.getByRole("checkbox", { name: "Kabel 1" }).uncheck();
  assert.equal(await p.getByRole("button", { name: "Uložit" }).count(), 0, "nothing is changed again");

  await p.getByText("Další možnosti").click();
  await p.getByText("Další známé sítě (2)").click();
  await p.getByRole("checkbox", { name: "Kabel 1" }).check();
  await p.getByRole("checkbox", { name: "Chata" }).check();
  await p.getByRole("checkbox", { name: "Domácí Wi-Fi" }).uncheck();
  await p.getByRole("spinbutton", { name: "Port" }).fill("80");
  assert.ok(await p.getByRole("button", { name: "Uložit" }).isDisabled(), "only for the administrator");
  await p.getByRole("spinbutton", { name: "Port" }).fill("29798");
  await p.getByText(
    "Telefony se připojí i tady: Kabel 1, Chata. Už ne tady: Domácí Wi-Fi. Nový port je 29798, telefony bude potřeba spárovat znovu. " +
      "Firewall pustí port 29798, jen z 10.0.0.0/24. V síti, kde teď nejsi, se firewall nastaví, až v ní budeš. " +
      "Připojené telefony se na chvíli odpojí. Systém se zeptá na heslo správce.",
  ).waitFor();

  const before = readFileSync(join(computer.root, "config/config.toml"), "utf8");
  // Settings that cannot be written leave the firewall alone.
  chmodSync(join(computer.root, "config"), 0o500);
  await press(p, "Uložit");
  await p.getByRole("alert").getByText("cannot write").waitFor();
  assert.doesNotMatch(computer.read("setup"), /--graphical/);
  chmodSync(join(computer.root, "config"), 0o700);
  // And if that shows only afterwards, the firewall is as it was again.
  writeFileSync(join(computer.dir, "broken"), "");
  await press(p, "Uložit");
  await p.getByRole("alert").getByText("cannot replace").waitFor();
  assert.match(computer.read("setup"), /--forget 11-aa\n(--plan\n)*--graphical --port 29797 --tailscale --home 11-aa --forget 22-bb --forget 33-cc$/m);
  rmSync(join(computer.root, "config/config.toml"), { recursive: true });
  writeFileSync(join(computer.root, "config/config.toml"), before);
  writeFileSync(join(computer.dir, "refused"), "");
  await press(p, "Uložit");
  await p.getByRole("alert").getByText("no password").waitFor();
  assert.equal(readFileSync(join(computer.root, "config/config.toml"), "utf8"), before, "without the password nothing is changed");
  assert.ok(await p.getByRole("checkbox", { name: "Chata" }).isChecked(), "what was set stays");
  rmSync(join(computer.dir, "refused"));
  await press(p, "Uložit");
  await p.getByText("192.168.50.1:29798").waitFor({ timeout: 30_000 });
  assert.match(computer.read("setup"), /^--graphical --port 29798 --tailscale --home 22-bb --home 33-cc --forget 11-aa$/m);
  assert.match(readFileSync(join(computer.root, "config/config.toml"), "utf8"), /^name = "studio"\nport = 29798$/m);

  computer.tailscale({ BackendState: "Running", Self: { TailscaleIPs: ["100.64.0.7"] } });
  await press(p, "Zkontrolovat");
  await p.getByText("Běží, adresa 100.64.0.7").waitFor({ timeout: 30_000 });
  assert.ok(await p.getByRole("checkbox", { name: "Tailscale" }).isChecked());
  assert.ok(await p.getByText("Kde počítač poslouchá").isVisible(), "what was opened stays open");
  assert.equal(await p.getByRole("link", { name: "Nastavit: Tailscale" }).count(), 0);
  await p.getByRole("checkbox", { name: "Tailscale" }).uncheck();
  await p.getByText("Přes Tailscale už ne.").waitFor();
  await press(p, "Zpět");
  await title(p, "studio");
});
