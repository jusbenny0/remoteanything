import type { Bytes, PrivateKey } from "../protocol/handshake.ts";
import { DeviceKey } from "../protocol/handshake.ts";

/** The computer that serves this page, once this browser is paired with it. */
export interface Computer {
  name: string;
  serverId: string;
  fingerprint: Bytes;
  key: DeviceKey;
}

interface Saved extends Omit<Computer, "key"> {
  privateKey: PrivateKey;
  publicKey: Bytes;
}

const STORE = "computer";
const ONLY = 0;
const TRIAL = 1;

/** IndexedDB, because `localStorage` cannot hold a key that scripts must not read. */
function access<T>(mode: IDBTransactionMode, use: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    const opening = indexedDB.open("remoteanything", 1);
    opening.onupgradeneeded = () => opening.result.createObjectStore(STORE);
    opening.onerror = () => reject(opening.error);
    opening.onsuccess = () => {
      const database = opening.result;
      const transaction = database.transaction(STORE, mode);
      const request = use(transaction.objectStore(STORE));
      transaction.oncomplete = () => {
        database.close();
        resolve(request.result);
      };
      transaction.onerror = transaction.onabort = () => {
        database.close();
        reject(transaction.error);
      };
    };
  });
}

/** `null` as well when the browser stores nothing, as some private windows do. */
export async function loadComputer(): Promise<Computer | null> {
  try {
    const saved = await access<Saved | undefined>("readonly", (store) => store.get(ONLY));
    if (!saved) return null;
    const { privateKey, publicKey, ...rest } = saved;
    return { ...rest, key: new DeviceKey(privateKey, publicKey) };
  } catch {
    return null;
  }
}

export async function saveComputer(computer: Computer | null): Promise<void> {
  try {
    if (!computer) return void (await access("readwrite", (store) => store.delete(ONLY)));
    const { key, ...rest } = computer;
    const saved: Saved = { ...rest, privateKey: key.privateKey, publicKey: key.publicKey };
    await access("readwrite", (store) => store.put(saved, ONLY));
  } catch {
    // The page keeps working until it is closed, then it has to pair again.
  }
}

/**
 * A key that survives a reload. Some browsers create one that scripts cannot
 * read but then fail to store it, which would show only the next day.
 */
export async function createKey(): Promise<DeviceKey> {
  const key = await DeviceKey.create();
  if (key.privateKey instanceof Uint8Array) return key;
  try {
    await access("readwrite", (store) => store.put(key.privateKey, TRIAL));
    const back = await access<CryptoKey>("readonly", (store) => store.get(TRIAL));
    await access("readwrite", (store) => store.delete(TRIAL));
    await new DeviceKey(back, key.publicKey).sign(key.publicKey);
    return key;
  } catch {
    return DeviceKey.createWithoutBrowser();
  }
}
