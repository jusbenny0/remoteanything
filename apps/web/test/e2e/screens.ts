import type { Page } from "playwright-core";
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
  await page.locator(".dock").waitFor();
}

/** How to get to every screen from the first one. */
export const SCREENS: Record<string, (page: Page, phone: Phone) => Promise<unknown>> = {
  mouse: async () => {},
  keyboard: async (page) => {
    await page.getByRole("button", { name: /^(Keyboard|Klávesnice)$/ }).click();
    await page.keyboard.type("Tak zítra v osm u nádraží, ten vlak jede jenom jednou");
  },
  "mouse-air": async (page) => {
    await page.evaluate(() => localStorage.setItem("settings", '{"airMouse":true}'));
    await page.reload();
    await page.locator(".air").waitFor();
  },
  "keyboard-stranded": async (page, phone) => {
    await page.getByRole("button", { name: /^(Keyboard|Klávesnice)$/ }).click();
    await page.keyboard.type("Tak zítra ");
    await phone.asked(() => phone.agent.world.typed.endsWith("Tak zítra "), "the beginning");
    await phone.agent.stop();
    await page.waitForTimeout(100);
    await page.keyboard.type("v osm");
    await page.locator(".stranded").waitFor();
  },
  "keyboard-whole": async (page) => {
    await page.getByRole("button", { name: /^(Keyboard|Klávesnice)$/ }).click();
    await page.getByRole("button", { name: /Whole|Celá/ }).click();
  },
  media: (page) => page.getByRole("button", { name: /^(Media|Média)$/ }).click(),
  remotes: (page) => page.locator(".dock").getByRole("button", { name: /^(Remotes|Ovladače)$/ }).click(),
  "remote-slides": (page) => open(page, "remote/slides"),
  "remote-video": (page) => open(page, "remote/video"),
  "remote-lamp": (page) => open(page, "remote/lamp"),
  "remote-reading": async (page) => {
    await open(page, "remote/reading");
    await page.locator(".remote-handle").click();
  },
  "remote-browser": (page) => open(page, "remote/browser"),
  ...Object.fromEntries(
    ["apps", "windows", "screen", "tasks", "files/Downloads", "clipboard", "sound", "power"].map((tool) => [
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
  actions: async (page) => {
    await open(page, "actions/add/lamp");
    await page.getByRole("button", { name: /Night/ }).click();
    await open(page, "actions/add/slides");
    await page.getByRole("button", { name: "Next" }).click();
    await open(page, "actions/0");
    await page.getByRole("button", { name: /QR/ }).click();
    await page.locator(".qr").waitFor();
    await open(page, "actions");
  },
  "action-link": async (page) => {
    await open(page, "actions/add/lamp");
    await page.getByRole("button", { name: /Night/ }).click();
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
  },
  computers: async (page) => {
    await open(page, "computers");
    await page.getByRole("button", { name: "Workshop" }).click();
  },
  "computers-add": async (page) => {
    await open(page, "computers");
    await page.getByRole("button", { name: /^(Add|Přidat)$/ }).click();
  },
  menu: async (page) => {
    const button = page.locator(".menu-button");
    if (await button.isVisible()) await button.click();
  },
  settings: async (page) => {
    const button = page.locator(".menu-button");
    if (await button.isVisible()) await button.click();
    await page.getByRole("button", { name: /Settings|Nastavení/ }).click();
  },
};

/** Opens the page again as if nobody had used it, and goes to one of them. */
export async function show(phone: Phone, name: string): Promise<void> {
  const { page } = phone;
  await page.evaluate(() => localStorage.clear());
  await page.goto("about:blank");
  await page.goto(phone.address);
  await page.locator(".dock").waitFor();
  phone.agent.world.active = {
    window: { id: "w", title: "Plan", app_name: "LibreOffice Impress", active: true, minimized: false, maximized: true, fullscreen: false },
    remotes: ["slides"],
  };
  await SCREENS[name]!(page, phone);
  await page.waitForTimeout(350);
}

/** Puts back what a screen took away from the computer. */
export async function leave(phone: Phone, name: string): Promise<void> {
  if (name === "keyboard-stranded") await phone.agent.listen(Number(new URL(phone.address).port));
}
