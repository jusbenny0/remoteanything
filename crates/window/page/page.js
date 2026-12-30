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
    network: "Network",
    networkWhere: "Where phones may connect",
    others: (n) => `Other known networks (${n})`,
    everywhere: "All private networks",
    everywhereWhy: "Also in a café or hotel anyone in the same network can reach this computer. The firewall still lets in only the networks chosen above.",
    interfaces: "config.toml names interfaces, so the networks above do not count.",
    tailscale: "Tailscale",
    tailscaleMissing: "It is not installed. With it phones connect from anywhere.",
    tailscaleLogin: "It is installed, but not signed in.",
    tailscaleOff: "It is turned off.",
    tailscaleRunning: (address) => `Running, address ${address}`,
    guide: "Guide",
    port: "Port",
    portWhy: "After a change, phones have to be paired again.",
    search: "Phones find this computer by its name",
    listening: "It listens on",
    nowhere: "Nowhere, only this computer itself.",
    check: "Check",
    save: "Save",
    changeNetworkOff: (name) => `“${name}”: phones no longer connect there.`,
    changeNetworkOn: (name) => `“${name}”: phones may connect there.`,
    changeNetworkLater: (name) => `“${name}”: the firewall is set up when you are connected there.`,
    changeTailscaleOff: "Phones no longer connect through Tailscale.",
    changeTailscaleOn: "Phones may connect through Tailscale.",
    changeRestart: "RemoteAnything starts again, connected phones are cut off for a moment.",
    passwordMaybe: "If the firewall runs, the system asks for the administrator password.",
    repair: "Fix",
    allGood: "Everything is in order.",
    findings: {
      agent_off: "RemoteAnything is not running, so no phone can connect. Start it.",
      autostart: "RemoteAnything does not start when you log in. Starting it here turns that on.",
      layouts_unknown: "This desktop does not tell its keyboard layout. If letters come out wrong, write layouts into config.toml.",
      wpctl: "The volume cannot be controlled. Install WirePlumber.",
      no_network: "This computer is in no local network. Connect it to Wi-Fi or a cable.",
      home_off: "This network is not chosen as home, so phones in it cannot connect. Choose it above if you are at home.",
      kernel: "The system does not let RemoteAnything listen for other devices.",
      port_taken: "Another program may use the port. End it, or choose another port above.",
      certificate: "The browser of the phone warns at the Tailscale name. Turn on HTTPS certificates in the settings of Tailscale.",
      discovery: "Phones do not find this computer by its name now. The QR code still works.",
      beside_home: "Another connection leads into the same subnet as your home network. If it is the same network, choose it above too.",
      input_waits: "Access to the mouse and keyboard is prepared, but does not hold yet. Restart the computer.",
      input_off: "The mouse and keyboard cannot be controlled. Allow it.",
      tailscale_missing: "Tailscale is not installed. That is fine if phones connect only at home.",
      tailscale_login: "Tailscale is not signed in. Sign in, or connect phones only at home.",
      tailscale_off: "Tailscale is turned off. Turn it on, or connect phones only at home.",
      tailscale_service: "The service of Tailscale is not running. Start Tailscale.",
      firewall_unknown: "The firewall could not be checked.",
      firewall_other: "Another firewall is active. Let in the port above there.",
      firewall_opened: "The firewall was opened by the setup. If phones still cannot connect, set it up again.",
      firewall_refused: "The firewall stays closed for Tailscale, as you chose.",
      firewall_shut: "The firewall may keep phones out. Open it.",
      firewall_own: "The interface is chosen in config.toml, so open the port for it in the firewall yourself.",
    },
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
    network: "Síť",
    networkWhere: "Kde se smí telefon připojit",
    others: (n) => `Další známé sítě (${n})`,
    everywhere: "Všechny soukromé sítě",
    everywhereWhy: "K počítači se pak dostane i kdokoli ve stejné síti v kavárně nebo hotelu. Firewall dál pouští jen sítě vybrané výš.",
    interfaces: "V config.toml jsou vybraná rozhraní, sítě výš proto neplatí.",
    tailscale: "Tailscale",
    tailscaleMissing: "Není nainstalovaný. Telefon se s ním připojí odkudkoli.",
    tailscaleLogin: "Je nainstalovaný, ale nepřihlášený.",
    tailscaleOff: "Je vypnutý.",
    tailscaleRunning: (address) => `Běží, adresa ${address}`,
    guide: "Návod",
    port: "Port",
    portWhy: "Po změně bude potřeba telefony spárovat znovu.",
    search: "Telefony najdou počítač podle jména",
    listening: "Kde počítač poslouchá",
    nowhere: "Nikde, jen sám pro sebe.",
    check: "Zkontrolovat",
    save: "Uložit",
    changeNetworkOff: (name) => `„${name}“: telefony se tam už nepřipojí.`,
    changeNetworkOn: (name) => `„${name}“: telefony se tam smějí připojit.`,
    changeNetworkLater: (name) => `„${name}“: firewall se nastaví, až v ní budeš připojený.`,
    changeTailscaleOff: "Přes Tailscale se telefony už nepřipojí.",
    changeTailscaleOn: "Přes Tailscale se telefony smějí připojit.",
    changeRestart: "RemoteAnything se spustí znovu, připojené telefony se na chvíli odpojí.",
    passwordMaybe: "Když běží firewall, systém se zeptá na heslo správce.",
    repair: "Opravit",
    allGood: "Všechno je v pořádku.",
    findings: {
      agent_off: "RemoteAnything neběží, takže se žádný telefon nepřipojí. Spusť ho.",
      autostart: "RemoteAnything se nespouští po přihlášení. Spuštěním tady se to zapne.",
      layouts_unknown: "Tahle plocha neřekne, jaké má rozložení klávesnice. Když se píšou jiná písmena, doplň layouts do config.toml.",
      wpctl: "Hlasitost nejde ovládat. Nainstaluj WirePlumber.",
      no_network: "Počítač není v žádné místní síti. Připoj ho k Wi-Fi nebo kabelem.",
      home_off: "Tahle síť není vybraná jako domácí, telefony se v ní nepřipojí. Jestli jsi doma, vyber ji výš.",
      kernel: "Systém nedovolí RemoteAnything poslouchat pro jiná zařízení.",
      port_taken: "Port možná používá jiný program. Ukonči ho, nebo výš zvol jiný port.",
      certificate: "Prohlížeč telefonu varuje u jména v Tailscale. V nastavení Tailscale zapni certifikáty HTTPS.",
      discovery: "Telefony teď počítač podle jména nenajdou. QR kód funguje dál.",
      beside_home: "Do stejné podsítě jako domácí síť vede ještě jiné připojení. Jestli je to tatáž síť, vyber ji výš taky.",
      input_waits: "Přístup k myši a klávesnici je připravený, ale ještě neplatí. Restartuj počítač.",
      input_off: "Myš a klávesnice nejdou ovládat. Povol to.",
      tailscale_missing: "Tailscale není nainstalovaný. Nevadí to, když se telefony připojují jen doma.",
      tailscale_login: "Tailscale není přihlášený. Přihlas ho, nebo telefony připojuj jen doma.",
      tailscale_off: "Tailscale je vypnutý. Zapni ho, nebo telefony připojuj jen doma.",
      tailscale_service: "Služba Tailscale neběží. Spusť Tailscale.",
      firewall_unknown: "Firewall se nepodařilo zkontrolovat.",
      firewall_other: "Běží jiný firewall. Povol v něm port uvedený výš.",
      firewall_opened: "Firewall je otevřený od instalace. Když se telefony přesto nepřipojí, nastav ho znovu.",
      firewall_refused: "Firewall zůstává pro Tailscale zavřený, jak jsi zvolil.",
      firewall_shut: "Firewall možná telefony nepustí. Otevři ho.",
      firewall_own: "Rozhraní je vybrané v config.toml, port pro něj ve firewallu otevři sám.",
    },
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
  const input = el("input", { type: "checkbox", id, defaultChecked: checked, checked, disabled });
  return el("label", { className: "row" }, el("span", {}, text, note && el("small", {}, note)), input);
}

/** Problems first; what is in order is only summed up. */
function findings(found) {
  const wrong = [...found.filter((f) => f.level === "problem"), ...found.filter((f) => f.level === "note")];
  const repair = { agent_off: "start", autostart: "start", input_off: "open_setup", firewall_shut: "open_setup", firewall_opened: "open_setup" };
  const row = (f) =>
    el(
      "li",
      { className: "row" },
      el("span", { className: f.level === "problem" ? "problem" : "" }, t.findings[f.key] ?? f.text),
      repair[f.key] && button(repair[f.key] === "start" ? t.start : t.repair, () => send({ do: repair[f.key] })),
    );
  const good = !wrong.some((f) => f.level === "problem");
  return el("div", { role: "status" }, good && el("p", {}, t.allGood), wrong.length > 0 && el("ul", { className: "group" }, ...wrong.map(row)));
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

  network: ({ network: n, busy }) => {
    const { settings: s, plan } = n;
    const row = (one) => choice(`net-${one.id}`, one.name, t[one.kind], one.chosen, one.kind === "open" && !one.chosen);
    const all = plan ? [...plan.networks, ...plan.away] : [];
    // Those that count are in sight, the rest of a long list is not.
    const first = plan ? [...plan.networks, ...plan.away.filter((one) => one.chosen)] : [];
    const rest = plan ? plan.away.filter((one) => !one.chosen) : [];
    const port = el("input", { id: "port", type: "number", min: 1024, max: 65535, value: s.port, defaultValue: s.port });
    const changes = el("ul", { className: "group" });
    const password = el("p", { className: "quiet" }, t.passwordMaybe);
    const save = button(busy ? t.waiting : t.save, () => send(wanted()), "main");
    const box = el("section", {}, el("p", { className: "quiet" }, t.changes), changes, password, actions(save));

    const changed = () => all.filter((one) => picked(`net-${one.id}`) !== one.chosen);
    const wanted = () => ({
      do: "save_network",
      port: Number(port.value),
      everywhere: picked("everywhere"),
      search: picked("search"),
      tailscale: plan ? picked("tailscale") : true,
      home: changed().filter((one) => !one.chosen).map((one) => one.id),
      forget: changed().filter((one) => one.chosen).map((one) => one.id),
    });
    const show = () => {
      const w = wanted();
      const lines = [];
      for (const one of changed()) {
        if (one.chosen) lines.push(t.changeNetworkOff(one.name));
        else if (plan.firewall && one.subnets.length === 0) lines.push(t.changeNetworkOn(one.name), t.changeNetworkLater(one.name));
        else lines.push(t.changeNetworkOn(one.name), plan.firewall && t.changeFirewall(w.port, one.subnets.join(", ")));
      }
      if (plan && w.tailscale !== plan.allowed) lines.push(w.tailscale ? t.changeTailscaleOn : t.changeTailscaleOff);
      const system = lines.length > 0 || w.port !== s.port;
      if (w.port !== s.port) lines.push(`${t.port}: ${s.port} → ${w.port}. ${t.portWhy}`);
      if (w.everywhere !== s.everywhere) lines.push(`${t.everywhere}: ${w.everywhere ? "✓" : "✕"}`);
      if (w.search !== s.search) lines.push(`${t.search}: ${w.search ? "✓" : "✕"}`);
      if (w.port !== s.port || w.everywhere !== s.everywhere || w.search !== s.search) lines.push(t.changeRestart);
      changes.replaceChildren(...lines.filter(Boolean).map((text) => el("li", { className: "row" }, el("span", {}, text))));
      box.hidden = lines.length === 0;
      password.hidden = !(system && plan?.firewall);
      save.disabled = busy || !port.checkValidity() || port.value === "";
    };
    setTimeout(show);

    const state = { missing: t.tailscaleMissing, login: t.tailscaleLogin, off: t.tailscaleOff, running: t.tailscaleRunning(n.tailscale.address ?? "") }[n.tailscale.state];
    const guide = n.tailscale.state !== "running" && el("div", { className: "row" }, el("a", { href: "https://tailscale.com/kb/1017/install", target: "_blank", rel: "noopener noreferrer" }, `${t.guide}: ${t.tailscale}`));
    const check = button(busy ? t.waiting : t.check, () => send({ do: "check" }));
    check.disabled = busy;
    return [
      heading(t.network),
      plan && el("h2", {}, t.networkWhere),
      el(
        "div",
        { className: "group", oninput: show },
        ...first.map(row),
        rest.length > 0 && el("details", { className: "more" }, el("summary", {}, t.others(rest.length)), ...rest.map(row)),
        choice("everywhere", t.everywhere, t.everywhereWhy, s.everywhere),
      ),
      s.interfaces && el("p", { className: "quiet" }, t.interfaces),
      el(
        "div",
        { className: "group", oninput: show },
        plan ? choice("tailscale", t.tailscale, state, plan.allowed) : el("div", { className: "row" }, el("span", {}, t.tailscale, el("small", {}, state))),
        guide,
      ),
      el(
        "div",
        { className: "group", oninput: show },
        plan && el("label", { className: "row" }, el("span", {}, t.port), port),
        choice("search", t.search, null, s.search),
      ),
      box,
      el("h2", {}, t.listening),
      n.listening.length > 0
        ? el("ul", { className: "group" }, ...n.listening.map((a) => el("li", { className: "row" }, el("span", {}, a))))
        : el("p", { className: "quiet" }, t.nowhere),
      n.findings && findings(n.findings),
      actions(check, button(t.back, () => send({ do: "cancel" }))),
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
      actions(button(t.pair, () => send({ do: "pair" }), "main"), button(t.network, () => send({ do: "open_network" }))),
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
  if (state.network) return "network";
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
  const kept = same ? [...main.querySelectorAll("input")].filter((i) => i.checked !== i.defaultChecked || i.value !== i.defaultValue).map((i) => [i.id, i.checked, i.value]) : [];
  const buttons = () => [...main.querySelectorAll("button, summary, input")];
  const focus = same ? buttons().indexOf(document.activeElement) : -1;
  const opened = same && main.querySelector("details")?.open;
  shown = { kind: view, what };
  const problem = state.error && el("p", { className: "problem", role: "alert" }, `${t.failed}: ${state.error}`);
  main.replaceChildren(...[problem, ...views[view](state)].filter(Boolean));
  for (const [id, checked, value] of kept) {
    const input = document.getElementById(id);
    if (input && !input.disabled) [input.checked, input.value] = [checked, value];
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
// The secret from the address works once and does not stay in the address. What
// it is exchanged for is only kept here, so a page loaded again has ended.
const secret = location.hash.slice(1);
history.replaceState(null, "", "/");
try {
  if (secret) {
    const answer = await fetch("begin", { method: "POST", body: secret });
    if (answer.ok) token = await answer.text();
  }
  if (token) await follow();
} catch {}
end();
