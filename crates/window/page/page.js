// The window. It shows what the program sends and sends back what a person
// chose; it decides nothing itself. Text from elsewhere is only ever set as text.

const words = {
  en: {
    pair: "Connect a phone",
    pairTitle: "Connect a phone",
    scan: "Point the camera of the phone at the code. The phone has to be in the same network.",
    scanTailscale: "Point the camera of the phone at the code. The phone needs Tailscale turned on.",
    code: "QR code for the phone",
    warns: "The phone warns about the page once",
    warnsWhy: "This computer made its certificate itself. Continue only if the certificate shows this SHA-256 fingerprint:",
    noWarning: "The browser of the phone must not warn. If it does, do not continue.",
    cancel: "Cancel",
    expired: "The code is no longer valid",
    again: "Show a new code",
    back: "Back",
    asks: (name) => `“${name}” wants to connect`,
    same: "Allow it only if the phone shows the same number.",
    means: "It will act as you: move the mouse, type and start programs. Allow only phones of people who may sit at this computer.",
    from: (address) => `Address ${address}`,
    sensitive: "Also allow files, the clipboard and the screen",
    remotes: "Add ready-made remotes for the programs on this computer",
    allow: "Allow",
    refuse: "Refuse",
    paired: (name) => `“${name}” is connected`,
    stays: "You can close this window, RemoteAnything keeps running.",
    done: "Done",
    phones: "Phones",
    none: "No phone is connected yet.",
    since: (date) => `Paired ${date}`,
    more: "files, clipboard, screen",
    remove: "Remove",
    removeOne: (name) => `Remove ${name}`,
    removeTitle: (name) => `Remove “${name}”?`,
    removeWhy: "The phone is disconnected at once and has to be paired again.",
    running: "Running",
    stopped: "RemoteAnything is not running",
    stoppedWhy: "No phone can control this computer now.",
    start: "Start",
    setupTitle: "Where may phones connect?",
    setupWhy: "Choose the network at home. Elsewhere nobody around reaches this computer.",
    wifi: "Wi-Fi",
    cable: "Cable, any network plugged into it",
    open: "Wi-Fi without a password, cannot be chosen",
    noNetworks: "No Wi-Fi or cable is connected now.",
    changes: "What changes in the system",
    changeInput: "Whoever is logged in at this computer may control the mouse and keyboard from programs.",
    changeFirewall: (port, from) => `The firewall lets in port ${port}, only from ${from}.`,
    changeSearch: "It also lets in the search for computers, UDP port 5353.",
    changeTailscale: (port) => `The firewall lets in port ${port} from your Tailscale.`,
    password: "The system asks for the administrator password.",
    next: "Continue",
    waiting: "Waiting for the system…",
    needInput: "The mouse and keyboard do not work yet.",
    needNetwork: "Phones cannot connect in this network.",
    needFirewall: "The firewall may keep phones out.",
    fix: "Set up",
    failed: "That did not work",
    gone: "This window has ended",
    goneWhy: "Open RemoteAnything again from the menu of applications. Phones stay connected.",
  },
  cs: {
    pair: "Připojit telefon",
    pairTitle: "Připoj telefon",
    scan: "Namiř na kód foťák telefonu. Telefon musí být ve stejné síti.",
    scanTailscale: "Namiř na kód foťák telefonu. Telefon musí mít zapnutý Tailscale.",
    code: "QR kód pro telefon",
    warns: "Telefon před stránkou jednou varuje",
    warnsWhy: "Certifikát si vytvořil tenhle počítač. Pokračuj, jen když má certifikát tenhle otisk SHA-256:",
    noWarning: "Prohlížeč telefonu varovat nesmí. Pokud varuje, nepokračuj.",
    cancel: "Zrušit",
    expired: "Kód už neplatí",
    again: "Ukázat nový kód",
    back: "Zpět",
    asks: (name) => `„${name}“ se chce připojit`,
    same: "Povol, jen když telefon ukazuje stejné číslo.",
    means: "Bude jednat za tebe: hýbat myší, psát a spouštět programy. Povoluj jen telefony lidí, kteří smějí sedět u tohohle počítače.",
    from: (address) => `Adresa ${address}`,
    sensitive: "Povolit i soubory, schránku a obrazovku",
    remotes: "Přidat hotové ovladače pro programy v počítači",
    allow: "Povolit",
    refuse: "Odmítnout",
    paired: (name) => `„${name}“ je připojený`,
    stays: "Okno můžeš zavřít, RemoteAnything běží dál.",
    done: "Hotovo",
    phones: "Telefony",
    none: "Zatím není připojený žádný telefon.",
    since: (date) => `Spárováno ${date}`,
    more: "soubory, schránka, obrazovka",
    remove: "Odebrat",
    removeOne: (name) => `Odebrat ${name}`,
    removeTitle: (name) => `Odebrat „${name}“?`,
    removeWhy: "Telefon se hned odpojí a bude ho potřeba spárovat znovu.",
    running: "Běží",
    stopped: "RemoteAnything neběží",
    stoppedWhy: "Teď počítač nemůže ovládat žádný telefon.",
    start: "Spustit",
    setupTitle: "Kde se smí telefon připojit?",
    setupWhy: "Vyber síť, kterou máš doma. Jinde se k počítači nikdo z okolí nedostane.",
    wifi: "Wi-Fi",
    cable: "Kabel, jakákoli síť do něj zapojená",
    open: "Wi-Fi bez hesla, vybrat nejde",
    noNetworks: "Teď není připojená žádná Wi-Fi ani kabel.",
    changes: "Co se v systému změní",
    changeInput: "Kdo je u počítače přihlášený, smí z programů ovládat myš a klávesnici.",
    changeFirewall: (port, from) => `Firewall pustí port ${port}, jen z ${from}.`,
    changeSearch: "Pustí i hledání počítačů, UDP port 5353.",
    changeTailscale: (port) => `Firewall pustí port ${port} z tvého Tailscale.`,
    password: "Systém se zeptá na heslo správce.",
    next: "Pokračovat",
    waiting: "Čeká se na systém…",
    needInput: "Myš a klávesnice zatím nejdou ovládat.",
    needNetwork: "V téhle síti se telefon nepřipojí.",
    needFirewall: "Firewall možná telefony nepustí.",
    fix: "Nastavit",
    failed: "Nepovedlo se to",
    gone: "Tohle okno skončilo",
    goneWhy: "Otevři RemoteAnything znovu z nabídky aplikací. Telefony zůstávají připojené.",
  },
};

let t = words.en;
let token = "";
const main = document.querySelector("main");
const dialog = document.querySelector("dialog");

/** An element with properties and children; strings become text. */
function el(tag, props = {}, ...children) {
  const e = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (name.startsWith("on") || name in e) e[name] = value;
    else e.setAttribute(name, value);
  }
  e.append(...children.filter((c) => c !== null && c !== undefined && c !== false));
  return e;
}

const heading = (text) => el("h1", { tabIndex: -1 }, text);
const button = (text, onclick, kind = "") => el("button", { type: "button", className: kind, onclick }, text);
const actions = (...buttons) => el("div", { className: "actions" }, ...buttons);

function choice(id, text, note, checked = false, disabled = false) {
  const input = el("input", { type: "checkbox", id, checked, disabled });
  return el("label", { className: "row" }, el("span", {}, text, note && el("small", {}, note)), input);
}

const picked = (id) => document.getElementById(id)?.checked ?? false;

async function send(action) {
  try {
    const answer = await fetch("do", { method: "POST", headers: { authorization: `Bearer ${token}` }, body: JSON.stringify(action) });
    if (!answer.ok) throw new Error(String(answer.status));
  } catch {
    end();
  }
}

function picture({ size, path }) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  for (const [k, v] of Object.entries({ viewBox: `0 0 ${size} ${size}`, class: "code", role: "img", "aria-label": t.code, "shape-rendering": "crispEdges" })) {
    svg.setAttribute(k, v);
  }
  const dark = document.createElementNS(ns, "path");
  dark.setAttribute("d", path);
  svg.append(dark);
  return svg;
}

const views = {
  code: ({ pairing: p }) => [
    heading(t.pairTitle),
    picture(p.code),
    el("p", {}, p.trusted ? t.scanTailscale : t.scan),
    p.trusted
      ? el("p", { className: "quiet" }, t.noWarning)
      : el("details", {}, el("summary", {}, t.warns), el("p", {}, t.warnsWhy), el("p", { className: "print" }, p.fingerprint)),
    actions(button(t.cancel, () => send({ do: "cancel" }))),
  ],

  ask: ({ pairing: p }) => {
    const decide = (accept) => () => {
      for (const b of main.querySelectorAll("button")) b.disabled = true;
      send({ do: "decide", device: p.device, number: p.number, accept, sensitive: picked("sensitive"), remotes: picked("remotes") });
    };
    const answers = [button(t.allow, decide(true), "main"), button(t.refuse, decide(false))];
    // The question appears by itself: a press meant for what was here before does not count.
    for (const b of answers) b.disabled = true;
    setTimeout(() => answers.forEach((b) => (b.disabled = false)), 700);
    return [
      heading(t.asks(p.name)),
      el("p", { className: "number" }, `${p.number.slice(0, 3)} ${p.number.slice(3)}`),
      el("p", {}, el("strong", {}, t.same)),
      el("p", { className: "quiet" }, t.means),
      el(
        "div",
        { className: "group" },
        choice("sensitive", t.sensitive),
        p.offer && choice("remotes", t.remotes, null, true),
      ),
      actions(...answers),
      el("p", { className: "quiet" }, t.from(p.peer)),
    ];
  },

  expired: () => [
    heading(t.expired),
    actions(button(t.again, () => send({ do: "pair" }), "main"), button(t.back, () => send({ do: "cancel" }))),
  ],

  paired: ({ pairing: p }) => [
    heading(t.paired(p.name)),
    el("p", {}, t.stays),
    actions(button(t.done, () => send({ do: "cancel" }), "main")),
  ],

  setup: ({ setup: s, busy }) => {
    const list = s.networks.map((n) =>
      choice(`net-${n.id}`, n.name, t[n.kind], n.chosen, n.chosen || n.kind === "open"),
    );
    const changes = el("ul", { className: "group" });
    const password = el("p", { className: "quiet" }, t.password);
    const chosen = () => s.networks.filter((n) => picked(`net-${n.id}`));
    const show = () => {
      const from = [...new Set(chosen().flatMap((n) => (n.ready ? [] : n.subnets)))];
      const lines = [s.input && t.changeInput];
      if (s.firewall) {
        lines.push(from.length > 0 && t.changeFirewall(s.port, from.join(", ")));
        lines.push(from.length > 0 && s.search && t.changeSearch, s.tailscale && t.changeTailscale(s.port));
      }
      const found = lines.filter(Boolean);
      changes.replaceChildren(...found.map((text) => el("li", { className: "row" }, el("span", {}, text))));
      changes.parentElement.hidden = found.length === 0;
      // Only the administrator can see whether the rules are still there.
      password.hidden = !(s.input || (s.firewall && (chosen().length > 0 || s.tailscale)));
    };
    const go = button(busy ? t.waiting : t.next, () => send({ do: "setup", networks: chosen().map((n) => n.id) }), "main");
    go.disabled = busy;
    setTimeout(show);
    return [
      heading(t.setupTitle),
      el("p", {}, t.setupWhy),
      list.length > 0 ? el("div", { className: "group", onchange: show }, ...list) : el("p", { className: "quiet" }, t.noNetworks),
      el("section", {}, el("p", { className: "quiet" }, t.changes), changes),
      password,
      actions(go, !s.first && button(t.back, () => send({ do: "cancel" }))),
    ];
  },

  stopped: ({ busy }) => {
    const go = button(t.start, () => send({ do: "start" }), "main");
    go.disabled = busy;
    return [heading(t.stopped), el("p", {}, t.stoppedWhy), actions(go)];
  },

  home: ({ computer, devices, need }) => {
    const date = new Intl.DateTimeFormat(document.documentElement.lang, { dateStyle: "medium" });
    const row = (d) => {
      const note = [t.since(date.format(d.paired_at * 1000)), d.sensitive && t.more].filter(Boolean).join(" · ");
      const remove = button(t.remove, () => confirm(d), "danger");
      remove.setAttribute("aria-label", t.removeOne(d.name));
      return el("li", { className: "row" }, el("span", {}, d.name, el("small", {}, note)), remove);
    };
    const problem = { input: t.needInput, network: t.needNetwork, firewall: t.needFirewall }[need];
    return [
      el("div", {}, heading(computer), el("p", { className: "quiet" }, t.running)),
      problem && el("div", { className: "group" }, el("div", { className: "row" }, el("span", {}, problem), button(t.fix, () => send({ do: "open_setup" })))),
      devices.length > 0 ? el("ul", { className: "group", "aria-label": t.phones }, ...devices.map(row)) : el("p", {}, t.none),
      actions(button(t.pair, () => send({ do: "pair" }), "main")),
    ];
  },
};

function confirm(device) {
  const close = () => dialog.close();
  const remove = () => {
    close();
    send({ do: "remove", device: device.id });
  };
  dialog.replaceChildren(
    el("h1", { id: "dialog-title" }, t.removeTitle(device.name)),
    el("p", {}, t.removeWhy),
    actions(button(t.remove, remove, "danger"), button(t.cancel, close)),
  );
  dialog.setAttribute("aria-labelledby", "dialog-title");
  dialog.showModal();
  dialog.querySelector(".actions button:last-child").focus();
}

function kind(state) {
  if (state.pairing) return state.pairing.step;
  if (state.setup) return "setup";
  return state.running ? "home" : "stopped";
}

let shown = { kind: "", what: "" };

function render(state) {
  const language = words[state.language] ? state.language : "en";
  t = words[language];
  document.documentElement.lang = language;
  const view = kind(state);
  const what = JSON.stringify(state);
  if (what === shown.what) return;
  const same = shown.kind === view;
  // What a person has set or opened, and where they are, stays.
  const kept = same ? [...main.querySelectorAll("input")].map((i) => [i.id, i.checked]) : [];
  const buttons = () => [...main.querySelectorAll("button, summary, input")];
  const focus = same ? buttons().indexOf(document.activeElement) : -1;
  const opened = same && main.querySelector("details")?.open;
  shown = { kind: view, what };
  const problem = state.error && el("p", { className: "problem", role: "alert" }, `${t.failed}: ${state.error}`);
  main.replaceChildren(...[problem, ...views[view](state)].filter(Boolean));
  for (const [id, checked] of kept) {
    const input = document.getElementById(id);
    if (input && !input.disabled) input.checked = checked;
  }
  if (opened && main.querySelector("details")) main.querySelector("details").open = true;
  if (!same) {
    if (dialog.open) dialog.close();
    scrollTo(0, 0);
    main.querySelector("h1").focus();
  } else if (focus >= 0) buttons()[focus]?.focus();
}

/** Never connects again: whoever listens on this port later is somebody else. */
function end() {
  if (shown.kind === "gone") return;
  shown = { kind: "gone", what: "" };
  sessionStorage.clear();
  if (dialog.open) dialog.close();
  main.replaceChildren(heading(t.gone), el("p", {}, t.goneWhy));
  main.querySelector("h1").focus();
  // Browsers allow it only in a window of its own.
  window.close();
}

async function follow() {
  const answer = await fetch("state", { headers: { authorization: `Bearer ${token}` } });
  if (!answer.ok) return;
  const reader = answer.body.pipeThrough(new TextDecoderStream()).getReader();
  let rest = "";
  for (;;) {
    const { value, done } = await reader.read();
    if (done) return;
    const lines = (rest + value).split("\n");
    rest = lines.pop();
    for (const line of lines) if (line) render(JSON.parse(line));
  }
}

t = navigator.language.startsWith("cs") ? words.cs : words.en;
// The secret from the address works once and does not stay in the address.
const secret = location.hash.slice(1);
history.replaceState(null, "", "/");
try {
  if (secret) {
    const answer = await fetch("begin", { method: "POST", body: secret });
    if (answer.ok) sessionStorage.setItem("token", await answer.text());
  }
  token = sessionStorage.getItem("token") ?? "";
  if (token) await follow();
} catch {}
end();
