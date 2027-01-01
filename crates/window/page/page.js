// The window. It shows what the program sends and sends back what a person
// chose; it decides nothing itself. Text from elsewhere is only ever set as text.

const words = {
  en: {
    pair: "Connect a phone",
    pairTitle: "Connect a phone",
    scan: "Join your home Wi-Fi on your phone. Open Camera, point it at this code and tap the link. If the browser warns, open Details here before you go on.",
    scanTailscale: "Turn on Tailscale on your phone. Open Camera, point it at this code and tap the link.",
    code: "QR code for the phone",
    warns: "Details",
    warnsWhy: "Your browser may warn the first time because it does not know this computer. Only at home, open the warning details and compare the SHA-256 fingerprint to the one below. If they match, choose Proceed (the name depends on your browser). If you cannot check, or you are on café Wi-Fi or any other network away from home, stop.",
    noWarning: "The browser of the phone must not warn. If it does, do not continue.",
    cancel: "Cancel",
    expired: "The code is no longer valid",
    again: "Show a new code",
    back: "Back",
    asks: (name) => `“${name}” wants to connect`,
    same: "Compare this number with the one on your phone. If they match, click Allow. Otherwise, click Refuse.",
    means: "Allow a phone you trust. It can move your mouse, type and open programs.",
    from: (address) => `Address ${address}`,
    sensitive: "Also allow files, the clipboard, the screen and the lights",
    remotes: "Add extra buttons for your apps",
    allow: "Allow",
    refuse: "Refuse",
    paired: (name) => `“${name}” is connected`,
    stays: "You can close this window, RemoteAnything keeps running.",
    done: "Done",
    phones: "Phones",
    none: "No phone is connected yet.",
    since: (date) => `Paired ${date}`,
    permissions: {
      input: ["Mouse and keyboard", "Whoever has this can do on the computer what a person sitting at it can, also change permissions."],
      media: ["Media"],
      audio: ["Volume"],
      power: ["Power", "Locks, suspends, restarts or turns off the computer."],
      launch: ["Applications"],
      windows: ["Windows"],
      processes: ["Running programs", "Sees what is running and can end it."],
      wake: ["Waking computers"],
    },
    sensitivePermissions: "Sensitive",
    sensitiveOnes: {
      files: ["Files", "Browses, opens and downloads files in the shared folders and uploads new ones."],
      clipboard: ["Clipboard", "Reads and changes what is copied, passwords too."],
      screen: ["Screen", "Sees everything on the screen."],
      lights: ["Lights", "Sees and controls the lights at home."],
      command: ["Commands", "Runs commands and scripts of remotes that are allowed on the computer."],
      http: ["Network requests", "Contacts other devices and sites through remotes that are allowed on the computer."],
      edit: ["Editing remotes", "Saves and changes remotes and turns on ready-made ones."],
      links: ["Quick actions", "Makes links that press one button without a paired phone."],
      update: ["Updating RemoteAnything", "Starts the installation of a newer signed version."],
    },
    allowOne: (name) => `Allow: ${name}`,
    cancelOne: (name) => `Cancel: ${name}`,
    otherPort: (port) => `The installer opened only port 9797 in the firewall of Windows, but RemoteAnything uses ${port}. Allow that port in the firewall yourself.`,
    remove: "Remove",
    removeOne: (name) => `Remove ${name}`,
    removeTitle: (name) => `Remove “${name}”?`,
    removeWhy: "The phone is disconnected at once and has to be paired again.",
    running: "Running",
    stopped: "RemoteAnything is not running",
    stoppedWhy: "No phone can control this computer now.",
    start: "Start",
    setupTitle: "Choose your home network",
    setupWhy: "At home, tick your Wi-Fi and click Continue. If this computer stays at home on a cable, tick that connection instead.",
    wifi: "Wi-Fi",
    cable: "Cable, any network plugged into it",
    open: "Wi-Fi without a password (unavailable)",
    noNetworks: "No Wi-Fi or cable is connected now.",
    changes: "Details",
    changeInput: "Whoever is logged in at this computer may control the mouse and keyboard from programs.",
    changeFirewall: (port, from) => `The firewall lets in port ${port}, only from ${from}.`,
    changeSearch: "It also lets in the search for computers, UDP port 5353.",
    changeTailscale: (port) => `The firewall lets in port ${port} from your Tailscale.`,
    password: "The system asks for the administrator password.",
    next: "Continue",
    waiting: "Waiting for the system…",
    needInput: "The mouse and keyboard do not work yet.",
    needNetwork: "Phones cannot connect in this network.",
    needFirewall: "Your phone may be unable to connect. Click Set up.",
    needPublic: "Windows is keeping phones out on this network.",
    homeQuestion: "Are you at home?",
    homeAdvice: "Only for a home network you trust, open Windows settings. Next to your current connection, choose Properties, then Private network.",
    openSettings: "Settings",
    yesSettings: "Yes, open settings",
    fix: "Set up",
    network: "Network",
    options: "More options",
    setUp: "Set up",
    networkWhere: "Home network",
    others: (n) => `Other known networks (${n})`,
    everywhere: "All private networks",
    everywhereWhy: "Also in a café or hotel anyone in the same network can reach this computer. The firewall still lets in only the networks chosen above.",
    interfaces: "Connections were chosen by hand in the file config.toml. As long as they are there, choosing a home network changes nothing.",
    tailscale: "Tailscale",
    tailscaleMissing: "It is not installed. With it phones connect from anywhere.",
    tailscaleLogin: "It is installed, but not signed in.",
    tailscaleOff: "It is turned off.",
    tailscaleRunning: (address) => `Running, address ${address}`,
    port: "Port",
    search: "Phones find this computer by its name",
    listening: "It listens on",
    nowhere: "Nowhere, only this computer itself.",
    check: "Check",
    save: "Save",
    changeTailscaleOff: "Not through Tailscale any more.",
    changeTailscaleOn: "Also through Tailscale.",
    changeOn: (names) => `Phones may also connect in: ${names}.`,
    changeOff: (names) => `No longer in: ${names}.`,
    changeLater: "For a network where you are not now, the firewall is set up when you are there.",
    changePort: (port) => `The new port is ${port}, phones have to be paired again.`,
    changeCut: "Connected phones are cut off for a moment.",
    repair: "Fix",
    allGood: "Everything is in order.",
    findings: {
      agent_off: "RemoteAnything is not running, so no phone can connect. Start it.",
      autostart: "RemoteAnything does not start when you log in. Starting it here turns that on.",
      autostart_off: "RemoteAnything does not start when you log in. Turn it on in the settings of Windows, among the startup apps.",
      layouts_unknown: "This desktop does not tell its keyboard layout. If letters come out wrong, write layouts into config.toml.",
      wpctl: "The phone cannot control the volume. WirePlumber is missing, the program that manages sound on Linux. Install the package wireplumber.",
      no_network: "This computer is in no local network. Connect it to Wi-Fi or a cable.",
      network_public: "Windows treats this network as public, so phones in it cannot connect. If it is your home, make it private in the settings of Windows.",
      network_unknown: "Windows does not tell which network this is.",
      administrator: "Programs that run as administrator, the lock screen and permission questions of Windows cannot be controlled.",
      home_off: "This network is not chosen as home, so phones in it cannot connect. Choose it if you are at home.",
      kernel: "The system does not let RemoteAnything listen for other devices.",
      port_taken: "Another program may use the port. End it, or choose another port in more options.",
      certificate: "The browser of the phone warns at the Tailscale name. Turn on HTTPS certificates in the settings of Tailscale.",
      discovery: "Phones do not find this computer by its name now. The QR code still works.",
      beside_home: "Another connection leads into the same subnet as your home network. If it is the same network, choose it too.",
      input_waits: "Access to the mouse and keyboard is prepared, but does not hold yet. Restart the computer.",
      input_off: "The mouse and keyboard cannot be controlled. Allow it.",
      tailscale_missing: "Tailscale is not installed. That is fine if phones connect only at home.",
      tailscale_login: "Tailscale is not signed in. Sign in, or connect phones only at home.",
      tailscale_off: "Tailscale is turned off. Turn it on, or connect phones only at home.",
      tailscale_service: "The service of Tailscale is not running. Start Tailscale.",
      firewall_unknown: "The firewall could not be checked.",
      firewall_other: "Another firewall is active. Let in the port of RemoteAnything there; it is in more options.",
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
    scan: "Připoj telefon k domácí Wi-Fi. Otevři foťák, namiř ho na kód a klepni na odkaz. Pokud prohlížeč varuje, nejdřív tady otevři Podrobnosti.",
    scanTailscale: "Zapni v telefonu Tailscale. Otevři foťák, namiř ho na kód a klepni na odkaz.",
    code: "QR kód pro telefon",
    warns: "Podrobnosti",
    warnsWhy: "Prohlížeč tě poprvé může varovat, protože nezná tenhle počítač. Jen doma otevři podrobnosti varování a porovnej otisk SHA-256 s tím níže. Když se shodují, klepni na Pokračovat (název záleží na prohlížeči). Když je nemůžeš porovnat nebo jsi na cizí síti třeba v kavárně, nepokračuj.",
    noWarning: "Prohlížeč telefonu varovat nesmí. Pokud varuje, nepokračuj.",
    cancel: "Zrušit",
    expired: "Kód už neplatí",
    again: "Ukázat nový kód",
    back: "Zpět",
    asks: (name) => `„${name}“ se chce připojit`,
    same: "Porovnej tohle číslo s číslem na telefonu. Když jsou stejná, klikni na Povolit. Jinak klikni na Odmítnout.",
    means: "Povol telefon, kterému věříš. Může hýbat myší, psát a spouštět programy.",
    from: (address) => `Adresa ${address}`,
    sensitive: "Povolit i soubory, schránku, obrazovku a světla",
    remotes: "Přidat další tlačítka pro tvoje aplikace",
    allow: "Povolit",
    refuse: "Odmítnout",
    paired: (name) => `„${name}“ je připojený`,
    stays: "Okno můžeš zavřít, RemoteAnything běží dál.",
    done: "Hotovo",
    phones: "Telefony",
    none: "Zatím není připojený žádný telefon.",
    since: (date) => `Spárováno ${date}`,
    permissions: {
      input: ["Myš a klávesnice", "Kdo má tohle právo, může na počítači udělat totéž co člověk u něj, tedy i změnit práva."],
      media: ["Média"],
      audio: ["Hlasitost"],
      power: ["Napájení", "Zamkne, uspí, restartuje nebo vypne počítač."],
      launch: ["Aplikace"],
      windows: ["Okna"],
      processes: ["Spuštěné programy", "Vidí, co běží, a může to ukončit."],
      wake: ["Buzení počítačů"],
    },
    sensitivePermissions: "Citlivá práva",
    sensitiveOnes: {
      files: ["Soubory", "Prohlíží, otevírá a stahuje soubory ve sdílených složkách a nahrává nové."],
      clipboard: ["Schránka", "Čte a mění, co je zkopírované, i hesla."],
      screen: ["Obrazovka", "Vidí všechno, co je na obrazovce."],
      lights: ["Světla", "Vidí a ovládá světla doma."],
      command: ["Příkazy", "Spouští příkazy a skripty z ovladačů povolených na počítači."],
      http: ["Požadavky do sítě", "Přes ovladače povolené na počítači se spojuje s jinými zařízeními a weby."],
      edit: ["Úpravy ovladačů", "Ukládá a mění ovladače a zapíná hotové."],
      links: ["Rychlé akce", "Vytváří odkazy, které zmáčknou jedno tlačítko i bez spárovaného telefonu."],
      update: ["Aktualizace RemoteAnything", "Spustí instalaci novější podepsané verze."],
    },
    allowOne: (name) => `Povolit: ${name}`,
    cancelOne: (name) => `Zrušit: ${name}`,
    otherPort: (port) => `Instalace otevřela v bráně firewall ve Windows jen port 9797, RemoteAnything ale používá ${port}. Povol ho v ní sám.`,
    remove: "Odebrat",
    removeOne: (name) => `Odebrat ${name}`,
    removeTitle: (name) => `Odebrat „${name}“?`,
    removeWhy: "Telefon se hned odpojí a bude ho potřeba spárovat znovu.",
    running: "Běží",
    stopped: "RemoteAnything neběží",
    stoppedWhy: "Teď počítač nemůže ovládat žádný telefon.",
    start: "Spustit",
    setupTitle: "Vyber domácí síť",
    setupWhy: "Doma zaškrtni svoji Wi-Fi a klikni na Pokračovat. Jestli je počítač doma pořád na kabelu, zaškrtni místo Wi-Fi tohle připojení.",
    wifi: "Wi-Fi",
    cable: "Kabel, jakákoli síť do něj zapojená",
    open: "Wi-Fi bez hesla (nejde vybrat)",
    noNetworks: "Teď není připojená žádná Wi-Fi ani kabel.",
    changes: "Podrobnosti",
    changeInput: "Kdo je u počítače přihlášený, smí z programů ovládat myš a klávesnici.",
    changeFirewall: (port, from) => `Firewall pustí port ${port}, jen z ${from}.`,
    changeSearch: "Pustí i hledání počítačů, UDP port 5353.",
    changeTailscale: (port) => `Firewall pustí port ${port} z tvého Tailscale.`,
    password: "Systém se zeptá na heslo správce.",
    next: "Pokračovat",
    waiting: "Čeká se na systém…",
    needInput: "Myš a klávesnice zatím nejdou ovládat.",
    needNetwork: "V téhle síti se telefon nepřipojí.",
    needFirewall: "Telefon se možná nepřipojí. Klikni na Nastavit.",
    needPublic: "Windows v téhle síti telefon nepustí.",
    homeQuestion: "Jsi doma?",
    homeAdvice: "Nastavení otevři jen v domácí síti, které věříš. U připojení, které právě používáš, vyber Vlastnosti a potom Soukromá síť.",
    openSettings: "Nastavení",
    yesSettings: "Ano, otevřít nastavení",
    fix: "Nastavit",
    network: "Síť",
    options: "Další možnosti",
    setUp: "Nastavit",
    networkWhere: "Domácí síť",
    others: (n) => `Další známé sítě (${n})`,
    everywhere: "Všechny soukromé sítě",
    everywhereWhy: "K počítači se pak dostane i kdokoli ve stejné síti v kavárně nebo hotelu. Firewall dál pouští jen sítě vybrané výš.",
    interfaces: "Připojení jsou vybraná ručně v souboru config.toml. Dokud tam jsou, výběr domácí sítě nic nezmění.",
    tailscale: "Tailscale",
    tailscaleMissing: "Není nainstalovaný. Telefon se s ním připojí odkudkoli.",
    tailscaleLogin: "Je nainstalovaný, ale nepřihlášený.",
    tailscaleOff: "Je vypnutý.",
    tailscaleRunning: (address) => `Běží, adresa ${address}`,
    port: "Port",
    search: "Telefony najdou počítač podle jména",
    listening: "Kde počítač poslouchá",
    nowhere: "Nikde, jen sám pro sebe.",
    check: "Zkontrolovat",
    save: "Uložit",
    changeTailscaleOff: "Přes Tailscale už ne.",
    changeTailscaleOn: "Nově i přes Tailscale.",
    changeOn: (names) => `Telefony se připojí i tady: ${names}.`,
    changeOff: (names) => `Už ne tady: ${names}.`,
    changeLater: "V síti, kde teď nejsi, se firewall nastaví, až v ní budeš.",
    changePort: (port) => `Nový port je ${port}, telefony bude potřeba spárovat znovu.`,
    changeCut: "Připojené telefony se na chvíli odpojí.",
    repair: "Opravit",
    allGood: "Všechno je v pořádku.",
    findings: {
      agent_off: "RemoteAnything neběží, takže se žádný telefon nepřipojí. Spusť ho.",
      autostart: "RemoteAnything se nespouští po přihlášení. Spuštěním tady se to zapne.",
      autostart_off: "RemoteAnything se po přihlášení nespouští. Zapni ho v nastavení Windows mezi aplikacemi po spuštění.",
      layouts_unknown: "Tahle plocha neřekne, jaké má rozložení klávesnice. Když se píšou jiná písmena, doplň layouts do config.toml.",
      wpctl: "Telefon neovládá hlasitost. Chybí WirePlumber, program, který v Linuxu řídí zvuk. Nainstaluj balíček wireplumber.",
      no_network: "Počítač není v žádné místní síti. Připoj ho k Wi-Fi nebo kabelem.",
      network_public: "Windows bere tuhle síť jako veřejnou, takže se v ní telefony nepřipojí. Jestli jsi doma, nastav ji ve Windows jako soukromou.",
      network_unknown: "Windows neřekly, která síť to je.",
      administrator: "Programy spuštěné jako správce, zamykací obrazovka a dotazy Windows na oprávnění ovládat nejdou.",
      home_off: "Tahle síť není vybraná jako domácí, telefony se v ní nepřipojí. Jestli jsi doma, vyber ji.",
      kernel: "Systém nedovolí RemoteAnything poslouchat pro jiná zařízení.",
      port_taken: "Port možná používá jiný program. Ukonči ho, nebo v dalších možnostech zvol jiný port.",
      certificate: "Prohlížeč telefonu varuje u jména v Tailscale. V nastavení Tailscale zapni certifikáty HTTPS.",
      discovery: "Telefony teď počítač podle jména nenajdou. QR kód funguje dál.",
      beside_home: "Do stejné podsítě jako domácí síť vede ještě jiné připojení. Jestli je to tatáž síť, vyber ji taky.",
      input_waits: "Přístup k myši a klávesnici je připravený, ale ještě neplatí. Restartuj počítač.",
      input_off: "Myš a klávesnice nejdou ovládat. Povol to.",
      tailscale_missing: "Tailscale není nainstalovaný. Nevadí to, když se telefony připojují jen doma.",
      tailscale_login: "Tailscale není přihlášený. Přihlas ho, nebo telefony připojuj jen doma.",
      tailscale_off: "Tailscale je vypnutý. Zapni ho, nebo telefony připojuj jen doma.",
      tailscale_service: "Služba Tailscale neběží. Spusť Tailscale.",
      firewall_unknown: "Firewall se nepodařilo zkontrolovat.",
      firewall_other: "Běží jiný firewall. Povol v něm port RemoteAnything, najdeš ho v dalších možnostech.",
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

/** What was found, each with a button if the window can solve it. */
function findings(found) {
  const repair = { agent_off: "start", autostart: "start", input_off: "open_setup", firewall_shut: "open_setup", firewall_opened: "open_setup" };
  const row = (f) =>
    el(
      "li",
      { className: "row" },
      el("span", { className: f.level === "problem" ? "problem" : "" }, t.findings[f.key] ?? f.text),
      repair[f.key] && button(repair[f.key] === "start" ? t.start : t.repair, () => send({ do: repair[f.key] })),
    );
  return found.length > 0 && el("ul", { className: "group" }, ...found.map(row));
}

/** Sensitive permissions that somebody ticked and has not confirmed. */
const unsure = new Set();

/** One permission of a phone. What is shown is always what holds. */
function permit(device, permission, [name, note], sensitive) {
  const id = `${permission}-${device.id}`;
  const holds = device.permissions.includes(permission);
  const set = (allowed) => send({ do: "permit", device: device.id, permission, allowed });
  if (holds) unsure.delete(id);
  const again = (row, focus) => {
    row.replaceWith(permit(device, permission, [name, note], sensitive));
    document.getElementById(focus).focus();
  };
  if (unsure.has(id)) {
    const answer = (text, label, key, kind, then) => {
      const b = button(text, () => {
        unsure.delete(id);
        then?.();
        again(row, id);
      }, kind);
      b.id = `${key}-${id}`;
      b.setAttribute("aria-label", label);
      return b;
    };
    const row = el(
      "div",
      { className: "row unsure", role: "group", "aria-label": name },
      el("span", {}, name, el("small", {}, note)),
      answer(t.allow, t.allowOne(name), "yes", "main", () => set(true)),
      answer(t.cancel, t.cancelOne(name), "no"),
    );
    return row;
  }
  const row = choice(id, name, note, holds);
  row.oninput = ({ target }) => {
    if (!sensitive || !target.checked) return set(target.checked);
    unsure.add(id);
    again(row, `no-${id}`);
  };
  row.lastChild.dataset.now = "";
  return row;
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
      el("details", { id: "setup-details" }, el("summary", {}, t.changes), changes),
      password,
      actions(go, !s.first && button(t.back, () => send({ do: "cancel" }))),
    ];
  },

  network: ({ network: n, busy }) => {
    const { settings: s, plan } = n;
    const row = (one) => choice(`net-${one.id}`, one.name, t[one.kind], one.chosen, one.kind === "open" && !one.chosen);
    const all = plan ? [...plan.networks, ...plan.away] : [];
    const first = plan ? [...plan.networks, ...plan.away.filter((one) => one.chosen)] : [];
    const rest = plan ? plan.away.filter((one) => !one.chosen) : [];
    const port = el("input", { id: "port", type: "number", min: 1024, max: 65535, value: s.port, defaultValue: s.port });
    const summary = el("p");
    const save = button(busy ? t.waiting : t.save, () => send(wanted()), "main");
    const box = el("section", { className: "save" }, summary, actions(save));

    const changed = () => all.filter((one) => picked(`net-${one.id}`) !== one.chosen);
    const wanted = () => ({
      do: "save_network",
      port: Number(port.value),
      everywhere: picked("everywhere"),
      search: picked("search"),
      // Without a box there is nothing to change.
      tailscale: document.getElementById("tailscale")?.checked ?? plan?.allowed ?? true,
      home: changed().filter((one) => !one.chosen).map((one) => one.id),
      forget: changed().filter((one) => one.chosen).map((one) => one.id),
    });
    const show = () => {
      const w = wanted();
      const [on, off] = [changed().filter((one) => !one.chosen), changed().filter((one) => one.chosen)];
      const names = (list) => list.map((one) => one.name).join(", ");
      const from = on.flatMap((one) => one.subnets);
      const moved = w.port !== s.port;
      const again = moved || w.everywhere !== s.everywhere || w.search !== s.search;
      const tailscale = plan && w.tailscale !== plan.allowed;
      const system = plan?.firewall && (on.length > 0 || off.length > 0 || tailscale || moved);
      const said = [
        on.length > 0 && t.changeOn(names(on)),
        off.length > 0 && t.changeOff(names(off)),
        tailscale && (w.tailscale ? t.changeTailscaleOn : t.changeTailscaleOff),
        moved && t.changePort(w.port),
        plan?.firewall && from.length > 0 && t.changeFirewall(w.port, from.join(", ")),
        plan?.firewall && on.some((one) => one.subnets.length === 0) && t.changeLater,
        again && t.changeCut,
        system && t.password,
      ].filter(Boolean);
      summary.textContent = said.join(" ");
      box.hidden = said.length === 0;
      save.disabled = busy || !port.checkValidity() || port.value === "";
    };
    setTimeout(show);

    const { state, address } = n.tailscale;
    const about = { missing: t.tailscaleMissing, login: t.tailscaleLogin, off: t.tailscaleOff, running: t.tailscaleRunning(address ?? "") }[state];
    const guide = el("a", { href: "https://tailscale.com/kb/1017/install", target: "_blank", rel: "noopener noreferrer", "aria-label": `${t.setUp}: ${t.tailscale}` }, t.setUp);
    const usable = plan && state !== "missing";

    // Only what keeps phones or the mouse from working comes first.
    const found = n.findings ?? [];
    const isUrgent = (f) => f.level === "problem" && f.key !== "wpctl";
    const others = found.filter((f) => !isUrgent(f) && f.level !== "ok");
    const good = n.findings && !found.some((f) => f.level === "problem");
    const check = button(busy ? t.waiting : t.check, () => send({ do: "check" }));
    check.disabled = busy;
    return [
      heading(t.network),
      n.unopened && el("p", { className: "problem" }, t.otherPort(n.unopened)),
      el("div", { role: "status" }, findings(found.filter(isUrgent))),
      first.length > 0 && el("h2", {}, t.networkWhere),
      first.length > 0 && el("div", { className: "group", oninput: show }, ...first.map(row)),
      el(
        "div",
        { className: "group", oninput: show },
        usable
          ? choice("tailscale", t.tailscale, about, plan.allowed)
          : el("div", { className: "row" }, el("span", {}, t.tailscale, el("small", {}, about)), state === "missing" && guide),
        state !== "missing" && state !== "running" && el("div", { className: "row" }, guide),
      ),
      el(
        "details",
        { id: "options", className: "options", oninput: show },
        el("summary", {}, t.options),
        s.interfaces && el("p", { className: "quiet" }, t.interfaces),
        el(
          "div",
          { className: "group" },
          rest.length > 0 && el("details", { id: "others", className: "more" }, el("summary", {}, t.others(rest.length)), ...rest.map(row)),
          choice("everywhere", t.everywhere, t.everywhereWhy, s.everywhere),
        ),
        el(
          "div",
          { className: "group" },
          plan && el("label", { className: "row" }, el("span", {}, t.port), port),
          choice("search", t.search, null, s.search),
        ),
        el("h2", {}, t.listening),
        n.listening.length > 0
          ? el("ul", { className: "group" }, ...n.listening.map((a) => el("li", { className: "row" }, el("span", {}, a))))
          : el("p", { className: "quiet" }, t.nowhere),
        findings(others),
        good && el("p", {}, t.allGood),
        actions(check),
      ),
      box,
      actions(button(t.back, () => send({ do: "cancel" }))),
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
      const remove = button(t.remove, () => confirm(d), "danger");
      remove.setAttribute("aria-label", t.removeOne(d.name));
      const about = el("span", {}, d.name, el("small", {}, t.since(date.format(d.paired_at * 1000))));
      const list = (of, sensitive) => Object.entries(of).map(([permission, text]) => permit(d, permission, text, sensitive));
      return el(
        "li",
        {},
        el("details", { id: `phone-${d.id}`, className: "more phone" }, el("summary", { className: "row" }, about), ...list(t.permissions, false), el("h2", {}, t.sensitivePermissions), ...list(t.sensitiveOnes, true), el("div", { className: "row" }, remove)),
      );
    };
    const problem = { input: t.needInput, network: t.needNetwork, firewall: t.needFirewall, public_network: t.needPublic }[need];
    const fix = need === "public_network"
      ? button(t.openSettings, confirmHome)
      : button(t.fix, () => send({ do: "open_setup" }));
    const pair = button(t.pair, () => send({ do: "pair" }), "main");
    pair.disabled = need === "public_network";
    return [
      el("div", {}, heading(computer), el("p", { className: "quiet" }, t.running)),
      problem && el("div", { className: "group" }, el("div", { className: "row" }, el("span", {}, problem), fix)),
      devices.length > 0 ? el("ul", { className: "group", "aria-label": t.phones }, ...devices.map(row)) : el("p", {}, t.none),
      actions(pair, button(t.network, () => send({ do: "open_network" }))),
    ];
  },
};

function confirmHome() {
  dialog.replaceChildren(
    el("h1", { id: "dialog-title" }, t.homeQuestion),
    el("p", {}, t.homeAdvice),
    actions(button(t.yesSettings, () => {
      dialog.close();
      send({ do: "open_home_settings" });
    }, "main"), button(t.cancel, () => dialog.close())),
  );
  dialog.setAttribute("aria-labelledby", "dialog-title");
  dialog.showModal();
  dialog.querySelector(".actions button:last-child").focus();
}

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
  const kept = same ? [...main.querySelectorAll("input")].filter((i) => i.dataset.now === undefined && (i.checked !== i.defaultChecked || i.value !== i.defaultValue)).map((i) => [i.id, i.checked, i.value]) : [];
  // By what it says, because others may appear before it.
  const name = (e) => e.id || e.textContent;
  const focus = same && main.contains(document.activeElement) && name(document.activeElement);
  const opened = same ? [...main.querySelectorAll("details[open]")].map((e) => name(e.id ? e : e.firstChild)) : [];
  shown = { kind: view, what };
  const problem = state.error && el("p", { className: "problem", role: "alert" }, `${t.failed}: ${state.error}`);
  main.replaceChildren(...[problem, ...views[view](state)].filter(Boolean));
  for (const [id, checked, value] of kept) {
    const input = document.getElementById(id);
    if (input && !input.disabled) [input.checked, input.value] = [checked, value];
  }
  for (const e of main.querySelectorAll("details")) e.open = opened.includes(name(e.id ? e : e.firstChild));
  if (!same) {
    unsure.clear();
    if (dialog.open) dialog.close();
    scrollTo(0, 0);
    main.querySelector("h1").focus();
  } else if (focus) [...main.querySelectorAll("button, summary, input, a, h1")].find((e) => name(e) === focus)?.focus();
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
