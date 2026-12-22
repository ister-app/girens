// What the page hands the core: where settings, tokens and the accounts are
// kept, who hears what happens, and what plays.

import type { Event, Host } from "./pkg/girens_bridge";
import { pagePlayer } from "./player-engine";

const SETTING = "girens.setting.";
const KEY = "girens.key.";
export const KEPT = "girens.kept.";

type Listener = (event: Event) => void;
const listeners = new Set<Listener>();

/** Hears what the core tells without being asked; gives how to stop. */
export function onEvent(listener: Listener): () => void {
    listeners.add(listener);
    return () => listeners.delete(listener);
}

function read(name: string): string | undefined {
    return localStorage.getItem(name) ?? undefined;
}

// Which account is in use is of this tab: another tab can be on another
// server. What a tab chose last is where a new tab starts.
const OF_TAB = new Set(["user-uuid"]);

export const host: Host = {
    readSetting: (key) =>
        (OF_TAB.has(key) ? sessionStorage.getItem(SETTING + key) : undefined) ?? read(SETTING + key),
    writeSetting: (key, value) => {
        if (OF_TAB.has(key)) sessionStorage.setItem(SETTING + key, value);
        localStorage.setItem(SETTING + key, value);
    },
    // A browser has no keyring a page may use: tokens are kept with the
    // rest, for this site only.
    lookupKey: (key) => read(KEY + key),
    storeKey: (key, _label, token) => localStorage.setItem(KEY + key, token),
    clearKey: (key) => localStorage.removeItem(KEY + key),
    readKept: (name) => read(KEPT + name),
    writeKept: (name, text) => localStorage.setItem(KEPT + name, text),
    event(event) {
        for (const listener of [...listeners]) {
            try {
                listener(event);
            } catch (error) {
                console.error(error);
            }
        }
    },
    player: pagePlayer,
};
