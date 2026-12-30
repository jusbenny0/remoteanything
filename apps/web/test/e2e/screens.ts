import type { Page } from "playwright-core";
import type { Light, Update } from "../../src/protocol/messages.ts";
import { Computer } from "../agent/computer.ts";
import type { Phone } from "./phone.ts";

const open = (page: Page, route: string) =>
  page.evaluate((to) => {
    history.replaceState(null, "", `#${to}`);
    dispatchEvent(new PopStateEvent("popstate"));
  }, route);

/** A remote that is being written. */
async function write(page: Page): Promise<void> {
  const button = (id: string, label: string, more = {}) => ({ type: "button", id, label, actions: [{ do: "keys", keys: "f5" }], ...more });
  const draft = {
    format: 1,
    id: "",
    name: "Workshop",
    rows: [
      { controls: [{ type: "touchpad" }] },
      { controls: [button("c1", "Refresh"), button("c2", "Louder", { icon: "volume-up" })] },
      { controls: [{ type: "slider", id: "c3", label: "Light", min: 0, max: 100, step: 5, actions: [{ do: "command", argv: ["lamp", "{value}"] }] }] },
    ],
  };
  await page.evaluate((text) => localStorage.setItem("draft", text), JSON.stringify(draft));
  await page.reload();
  await page.locator(".stage").waitFor();
}

const COLOURED = { level: 0.72, temperature: undefined, color: { hue: 265, saturation: 0.7 } };

/** The only light of a computer. */
async function lit(page: Page, phone: Phone, more: Partial<Light>): Promise<void> {
  const { computer } = phone.agent.world;
  computer.lights = [{ ...computer.lights[0]!, ...more }] as typeof computer.lights;
  await open(page, "own/lights");
  await page.locator(".lamp").waitFor();
}

/** Chooses something for the quick actions, the way a person does it. */
async function choose(page: Page, remote: RegExp, control: RegExp): Promise<void> {
  await open(page, "actions");
  await page.getByRole("button", { name: /^(Add|Přidat)$/ }).click();
  await page.getByRole("button", { name: remote }).click();
  await page.getByRole("button", { name: control }).click();
  await page.getByRole("button", { name: /^(Add|Přidat)$/ }).waitFor();
}

/** The computer says something else about its version, to a page that comes anew. */
async function learn(page: Page, phone: Phone, route: string, more: Partial<Update>): Promise<void> {
  phone.agent.world.update = { ...phone.agent.world.update, ...more };
  await page.reload();
  await open(page, route);
  await page.locator(".home-newer, .version").first().waitFor();
}

/** What cannot be seen on a screen. */
const help = (route: string) => async (page: Page) => {
  await open(page, route);
  await page.getByRole("button", { name: /^(Help|Nápověda)$/ }).click();
  await page.locator(".help li").first().waitFor();
};

/** How to get to every screen from the first one. */
export const SCREENS: Record<string, (page: Page, phone: Phone) => Promise<unknown>> = {
  mouse: (page) => open(page, "mouse"),
  keyboard: async (page) => {
    await open(page, "keyboard");
    await page.locator(".writing textarea").focus();
    await page.keyboard.type("Tak zítra v osm u nádraží, ten vlak jede jenom jednou");
  },
  "mouse-help": help("mouse"),
  "keyboard-help": help("keyboard"),
  "screen-help": help("own/screen"),
  "actions-help": help("actions"),
  "edit-help": help("edit"),
  "mouse-air": async (page) => {
    await page.evaluate(() => localStorage.setItem("settings", '{"airMouse":true,"clickButtons":true}'));
    await page.reload();
    await open(page, "mouse");
    await page.locator(".air").waitFor();
  },
  "keyboard-stranded": async (page, phone) => {
    await open(page, "keyboard");
    await page.locator(".writing textarea").focus();
    await page.keyboard.type("Tak zítra ");
    await phone.asked(() => phone.agent.world.typed.endsWith("Tak zítra "), "the beginning");
    await phone.agent.stop();
    await page.waitForTimeout(100);
    await page.keyboard.type("v osm");
    await page.locator(".stranded").waitFor();
  },
  "keyboard-whole": async (page) => {
    await open(page, "keyboard");
    await page.getByRole("button", { name: /Whole|Celá/ }).click();
  },
  media: (page) => open(page, "media"),
  "media-two": async (page, phone) => {
    const { players, computer } = phone.agent.world;
    const [one] = players;
    players.push({ ...one!, id: "second", title: "How a wooden bridge is built across a river step by step" });
    computer.audio.outputs[0]!.name = "Vestavěný zvukový adaptér Analogové stereo";
    await page.reload();
    await open(page, "media");
    await page.locator(".media-player").waitFor();
  },
  "media-muted": async (page, phone) => {
    await open(page, "media");
    await page.locator(".mute").click();
    await phone.asked(() => phone.agent.world.volume.muted, "silence");
  },
  remotes: async (page) => {
    await page.evaluate(() => localStorage.setItem("favourites", JSON.stringify(["lamp", "own:files"])));
    await page.reload();
    await open(page, "remotes");
    await page.locator(".list .star").nth(1).waitFor();
  },
  "remotes-add": async (page) => {
    await open(page, "remotes");
    await page.getByRole("button", { name: /^(New remote|Nový ovladač)$/ }).click();
  },
  "remotes-lacking": async (page) => {
    await open(page, "remotes");
    await page.getByRole("searchbox").fill("free sp");
  },
  "remotes-ready": (page) => open(page, "remotes/ready"),
  "remotes-missing": async (page) => {
    await open(page, "remotes/ready");
    await page.locator("summary").click();
  },
  "remote-slides": (page) => open(page, "remote/slides"),
  "remote-video": (page) => open(page, "remote/video"),
  "remote-lamp": (page) => open(page, "remote/lamp"),
  "remote-reading": async (page) => {
    await open(page, "remote/reading");
    await page.locator(".remote-handle").click();
  },
  "remote-browser": (page) => open(page, "remote/browser"),
  ...Object.fromEntries(
    ["apps", "windows", "screen", "tasks", "files/Downloads", "clipboard", "sound", "lights", "power"].map((tool) => [
      `own-${tool.split("/")[0]}`,
      (page: Page) => open(page, `own/${tool}`),
    ]),
  ),
  "own-screen-writing": async (page) => {
    await open(page, "own/screen");
    await page.locator(".tool-foot").getByRole("button", { name: /^(Keyboard|Klávesnice)$/ }).click();
  },
  "own-file-open": async (page) => {
    await open(page, "own/files/Downloads");
    await page.getByText("timetable.pdf").click();
  },
  "own-task-open": async (page) => {
    await open(page, "own/tasks");
    await page.locator(".list-main").first().click();
  },
  "own-window-touched": async (page) => {
    await open(page, "own/windows");
    await page.locator(".list-main").nth(1).click();
  },
  "own-light-off": (page, phone) => lit(page, phone, { on: false }),
  "own-light-white": (page, phone) => lit(page, phone, {}),
  "own-light-colour": (page, phone) => lit(page, phone, COLOURED),
  "own-light-dimmed": (page, phone) => lit(page, phone, { ...COLOURED, level: 0.05 }),
  "own-light-away": (page, phone) => lit(page, phone, { available: false, on: false }),
  "own-light-plain": (page, phone) => lit(page, phone, { has_level: false, has_temperature: false, has_color: false, level: undefined, temperature: undefined }),
  "own-light-one": async (page) => {
    await open(page, "own/lights");
    await page.locator(".lamp-tiles button").first().click();
    await page.locator(".lamp-tiles").waitFor({ state: "detached" });
  },
  "own-light-wheel": async (page, phone) => {
    await lit(page, phone, COLOURED);
    await page.locator(".lamp-more").click();
    await page.locator(".lamp-wheel").waitFor();
  },
  "own-light-warmth": async (page, phone) => {
    await lit(page, phone, {});
    await page.locator(".lamp-more").click();
    await page.locator(".lamp-whites").waitFor();
  },
  "own-power-sure": async (page) => {
    await open(page, "own/power");
    await page.getByRole("button", { name: /^(Shut down|Vypnout)$/ }).click();
  },
  "pick-when": async (page) => {
    await open(page, "own/power");
    await page.locator(".pick").click();
  },
  "pick-icon": async (page) => {
    await write(page);
    await open(page, "edit/1/0");
    await page.locator(".pick").nth(1).click();
  },
  actions: async (page) => {
    await choose(page, /^Study lamp$/, /Night/);
    await choose(page, /^(Slides|Prezentace)$/, /Next|Další/);
    await open(page, "actions/0");
    await page.getByRole("button", { name: /QR/ }).click();
    await page.locator(".qr").waitFor();
    await open(page, "actions");
  },
  "actions-light": async (page) => {
    await open(page, "actions/add/own:lights");
    await page.locator(".list-main").first().waitFor();
  },
  "action-link": async (page) => {
    await choose(page, /^Study lamp/, /Night/);
    await open(page, "actions/0");
    await page.getByRole("button", { name: /QR/ }).click();
    await page.locator(".qr").waitFor();
  },
  "action-run": async (page, phone) => {
    phone.agent.world.perform({ type: "links.create", name: "Lights off", remote: "lamp", control: "scene", valid_s: 60 });
    await page.goto(page.url().replace(/#.*/, "") + phone.agent.world.computer.links.at(-1)!.url!.slice(1));
    await page.locator(".run").waitFor();
  },
  "edit-whole": async (page) => {
    await write(page);
    await open(page, "edit");
  },
  "edit-button": async (page) => {
    await write(page);
    await open(page, "edit/1/0");
  },
  "edit-slider": async (page) => {
    await write(page);
    await open(page, "edit/2/0");
    await page.locator("summary").click();
  },
  computers: async (page) => {
    await open(page, "computers");
    await page.locator(".list [aria-expanded]").click();
  },
  "computers-add": async (page) => {
    await open(page, "computers");
    await page.getByRole("button", { name: /^(Add|Přidat)$/ }).click();
  },
  "computer-status": async (page) => {
    await open(page, "computers");
    await page.locator(".list-main").first().click();
    await page.getByText(/^\d+\sms$/).waitFor();
  },
  menu: async (page) => {
    const button = page.locator(".menu-button");
    if (await button.isVisible()) await button.click();
  },
  settings: async (page) => {
    await open(page, "settings");
  },
  "remotes-newer": (page, phone) => learn(page, phone, "remotes", { available: { version: "0.3.0" } }),
  "settings-newer": (page, phone) => learn(page, phone, "settings", { available: { version: "0.3.0" } }),
  "settings-updating": (page, phone) => learn(page, phone, "settings", { available: { version: "0.3.0" }, installing: true }),
  "settings-failed": (page, phone) =>
    learn(page, phone, "settings", {
      available: { version: "0.3.0" },
      failed: { message: "the version from before runs again: version 0.3.0 does not start", at: 1 },
      setup: true,
    }),
  "settings-forbidden": async (page, phone) => {
    for (const device of phone.agent.devices.values()) device.permissions = device.permissions.filter((each) => each !== "update");
    await learn(page, phone, "settings", { available: { version: "0.3.0" } });
  },
};

/** Opens the page again as if nobody had used it, and goes to one of them. */
export async function show(phone: Phone, name: string): Promise<void> {
  const { page } = phone;
  await page.evaluate(() => localStorage.clear());
  await page.goto("about:blank");
  await page.goto(phone.address);
  await page.locator(".stage").waitFor();
  phone.agent.world.active = {
    window: { id: "w", title: "Plan", app_name: "LibreOffice Impress", active: true, minimized: false, maximized: true, fullscreen: false },
    remotes: ["slides"],
  };
  await SCREENS[name]!(page, phone);
  await page.waitForTimeout(350);
}

/** Puts back what a screen took away from the computer. */
export async function leave(phone: Phone, name: string): Promise<void> {
  if (name === "media-muted") phone.agent.world.volume.muted = false;
  if (name === "media-two") {
    phone.agent.world.players.pop();
    phone.agent.world.computer.audio.outputs[0]!.name = "Speakers";
  }
  if (name.startsWith("own-light-")) phone.agent.world.computer.lights = new Computer().lights;
  phone.agent.world.update = { version: "0.2.0", possible: true };
  if (name === "settings-forbidden") for (const device of phone.agent.devices.values()) device.permissions = [...device.permissions, "update"];
  if (name === "keyboard-stranded") await phone.agent.listen(Number(new URL(phone.address).port));
}
