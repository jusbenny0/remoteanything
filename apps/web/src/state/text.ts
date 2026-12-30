import { settings } from "./settings.ts";
import { useValue } from "./value.ts";

const en = {
  menu: "Menu",
  close: "Close",
  mouse: "Mouse",
  leftButton: "Left",
  rightButton: "Right",
  touchpad: "Touchpad",
  keyboard: "Keyboard",
  writeHere: "Write here",
  unwritable: "The keyboard layout of the computer does not have this character.",
  wholeKeyboard: "Whole keyboard",
  phoneKeyboard: "Keyboard of the phone",
  keys: {
    space: "Space",
    left: "Left",
    right: "Right",
    up: "Up",
    down: "Down",
    backspace: "Backspace",
    enter: "Enter",
  } as Record<string, string>,
  computer: "Computer",
  settings: "Settings",
  status: "Connection",

  connecting: "Connecting…",
  noAnswer: (name: string) => `${name} does not answer`,
  connected: "Connected",
  notConnected: "Not connected",
  tryNow: "Try now",

  pairTitle: "Connect this device to your computer",
  pairRun: "On the computer run",
  pairScan: "and scan the code with the camera of the phone.",
  pairOr: "Without a camera run",
  pairByCode: "Continue with digits",
  pairAsking: (name: string) => `Confirm on ${name}`,
  pairType: "Type this on the computer",
  pairWait: "Connecting…",
  pairAgain: "Try again",
  pairClosed: "The computer is not waiting for a device. Run the command first.",
  pairRejected: "The computer did not accept this device.",
  pairUnreachable: "The computer does not answer.",
  outdated: "The computer has another version of this page.",
  reload: "Reload",
  revoked: "This device was removed on the computer.",
  replaced: (name: string) => `Another computer is at this address now: ${name}`,
  theComputer: "the computer",

  forget: "Forget this computer",
  forgetSure: "Forget it. I will have to pair again.",
  address: "Address",
  delay: "Delay",
  permissions: "Allowed",
  permission: {
    input: "mouse and keyboard",
    media: "media",
    audio: "volume",
    power: "power",
    launch: "applications",
    command: "commands",
    http: "network requests",
  } as Record<string, string>,

  pointerSpeed: "Pointer speed",
  scrollSpeed: "Scrolling speed",
  naturalScroll: "Page follows the fingers",
  mouseButtons: "Mouse buttons",
  vibration: "Vibration",
  theme: "Appearance",
  language: "Language",
  automatic: "Automatic",
  light: "Light",
  dark: "Dark",
};

export type Text = typeof en;

const cs: Text = {
  menu: "Nabídka",
  close: "Zavřít",
  mouse: "Myš",
  leftButton: "Levé",
  rightButton: "Pravé",
  touchpad: "Dotyková plocha",
  keyboard: "Klávesnice",
  writeHere: "Tady piš",
  unwritable: "Tenhle znak rozložení klávesnice v počítači nemá.",
  wholeKeyboard: "Celá klávesnice",
  phoneKeyboard: "Klávesnice telefonu",
  keys: {
    space: "Mezerník",
    left: "Vlevo",
    right: "Vpravo",
    up: "Nahoru",
    down: "Dolů",
    backspace: "Backspace",
    enter: "Enter",
  },
  computer: "Počítač",
  settings: "Nastavení",
  status: "Spojení",

  connecting: "Připojuji…",
  noAnswer: (name) => `${name} neodpovídá`,
  connected: "Připojeno",
  notConnected: "Nepřipojeno",
  tryNow: "Zkusit hned",

  pairTitle: "Připoj tohle zařízení k počítači",
  pairRun: "Na počítači spusť",
  pairScan: "a na kód namiř foťák telefonu.",
  pairOr: "Bez foťáku spusť",
  pairByCode: "Pokračovat s číslicemi",
  pairAsking: (name) => `Potvrď na počítači ${name}`,
  pairType: "Tohle napiš na počítači",
  pairWait: "Připojuji…",
  pairAgain: "Zkusit znovu",
  pairClosed: "Počítač teď na žádné zařízení nečeká. Nejdřív na něm spusť příkaz.",
  pairRejected: "Počítač tohle zařízení nepřijal.",
  pairUnreachable: "Počítač neodpovídá.",
  outdated: "Počítač má jinou verzi téhle stránky.",
  reload: "Načíst znovu",
  revoked: "Tohle zařízení někdo na počítači odebral.",
  replaced: (name) => `Na téhle adrese je teď jiný počítač: ${name}`,
  theComputer: "počítač",

  forget: "Zapomenout počítač",
  forgetSure: "Opravdu zapomenout. Budu ho muset spárovat znovu.",
  address: "Adresa",
  delay: "Zpoždění",
  permissions: "Povoleno",
  permission: {
    input: "myš a klávesnice",
    media: "média",
    audio: "hlasitost",
    power: "napájení",
    launch: "aplikace",
    command: "příkazy",
    http: "požadavky do sítě",
  },

  pointerSpeed: "Rychlost kurzoru",
  scrollSpeed: "Rychlost posouvání",
  naturalScroll: "Stránka jde za prsty",
  mouseButtons: "Tlačítka myši",
  vibration: "Vibrace",
  theme: "Vzhled",
  language: "Jazyk",
  automatic: "Automaticky",
  light: "Světlý",
  dark: "Tmavý",
};

export function language(): "en" | "cs" {
  const chosen = settings.get().language;
  if (chosen !== "auto") return chosen;
  return navigator.languages.some((l) => /^(cs|sk)\b/.test(l)) ? "cs" : "en";
}

export function useText(): Text {
  useValue(settings);
  return language() === "cs" ? cs : en;
}
