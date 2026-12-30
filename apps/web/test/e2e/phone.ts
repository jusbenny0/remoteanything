import type { Browser, BrowserContextOptions, CDPSession, Locator, Page } from "playwright-core";
import { chromium, firefox } from "playwright-core";
import { Agent } from "../agent/agent.ts";

export type Engine = "chromium" | "firefox";

export const PHONE = { width: 412, height: 915 };

/** A browser with the client open, and the agent it talks to. */
export class Phone {
  readonly agent: Agent;
  readonly page: Page;
  readonly address: string;
  /** Everything the page complained about. */
  readonly problems: string[] = [];
  #touch: CDPSession | null = null;

  private constructor(agent: Agent, page: Page, address: string) {
    this.agent = agent;
    this.page = page;
    this.address = address;
    page.on("pageerror", (error) => this.problems.push(String(error)));
    page.on("console", (message) => {
      const text = message.text();
      // Both browsers report a computer that is away; that is what some tests are about.
      if (message.type() === "error" && !/WebSocket|connection to ws|can’t establish|ERR_CONNECTION_REFUSED/.test(text)) this.problems.push(text);
    });
  }

  static async open(browser: Browser, options: BrowserContextOptions = {}, agent = new Agent()): Promise<Phone> {
    const address = await agent.listen();
    const context = await browser.newContext({ viewport: PHONE, hasTouch: true, locale: "en-GB", ...options });
    context.setDefaultTimeout(5_000);
    const page = await context.newPage();
    // Somebody who has opened the mouse before.
    await page.addInitScript(() => location.protocol === "http:" && localStorage.setItem("knowsGestures", "true"));
    return new Phone(agent, page, address);
  }

  /** Opens the client the way the QR code does and waits until it is connected. */
  async pair(place = ""): Promise<void> {
    await this.page.goto(`${this.address}/${this.agent.invite()}`);
    await this.page.locator(".stage").waitFor();
    if (place) await this.page.goto(`${this.address}/${place}`);
  }

  /** A line of a list by its name, whatever is written below it. */
  row(name: string): Locator {
    return this.page.locator(".list-main", { has: this.page.getByText(name, { exact: true }) });
  }

  /** Settings of somebody who has been here before. */
  async prefer(settings: object): Promise<void> {
    await this.page.addInitScript((text) => localStorage.setItem("settings", text), JSON.stringify(settings));
  }

  /** Picks from what opens at the bottom when there are many, else from what stands there. */
  async pick(label: string, option: string): Promise<void> {
    await this.page.getByRole("button", { name: new RegExp(`^${label}: `) }).click();
    await this.page.getByRole("option", { name: option, exact: true }).click();
    // What opened it gets the focus back.
    await this.page.locator(".pick:focus").waitFor();
  }

  async close(): Promise<void> {
    await this.page.context().close();
    await this.agent.stop();
  }

  /** Real touches with any number of fingers. Only Chromium can do this. */
  async touch(type: "touchStart" | "touchMove" | "touchEnd" | "touchCancel", ...points: [number, number][]): Promise<void> {
    this.#touch ??= await this.page.context().newCDPSession(this.page);
    const touchPoints = points.map(([x, y], id) => ({ x, y, id }));
    await this.#touch.send("Input.dispatchTouchEvent", { type, touchPoints });
  }

  /** Waits until the agent was asked for something. */
  async asked(what: (log: Agent["log"]) => boolean, hint: string): Promise<void> {
    for (let i = 0; i < 100; i++) {
      if (what(this.agent.log)) return;
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    throw new Error(`${hint}: ${JSON.stringify(this.agent.log.slice(-8))}`);
  }
}

export function launch(engine: Engine): Promise<Browser> {
  return (engine === "chromium" ? chromium : firefox).launch();
}
