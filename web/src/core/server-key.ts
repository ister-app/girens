// What a server is called in an address of the page, so that a link leads
// to the same server in another tab, on another device and for someone
// else who may use it: the host of an Ister server, the id of a Plex one.

import type { Account } from "./bridge";

/** Stands in an address for "the server used last". */
export const LAST = "-";

/** The address to ask a server at, as the core makes it of what was typed. */
export function addressOf(typed: string): string {
    const address = typed.trim().replace(/\/+$/, "");
    if (address.includes("://")) return address;
    const host = address.replace(/^\[([^\]]*)\].*$/, "$1").split(/[/:]/)[0].toLowerCase();
    const atHome =
        !host.includes(".") ||
        /^\d+(\.\d+){3}$/.test(host) ||
        [".local", ".lan", ".internal", ".home.arpa"].some((ending) => host.endsWith(ending));
    return `${atHome ? "http" : "https"}://${address}`;
}

/** The host of an address that was typed, with its port when it has one. */
export function hostOf(typed: string): string | undefined {
    try {
        return new URL(addressOf(typed)).host.toLowerCase() || undefined;
    } catch {
        return undefined;
    }
}

/** What the server an account used last is called in an address. */
export function keyOf(account: Account): string | undefined {
    if (account.kind === "ister") return account.serverUrl ? hostOf(account.serverUrl) : undefined;
    return account.serverId ?? undefined;
}

/** Whether a name from an address can be that of an Ister server: a host. */
export function looksLikeHost(key: string): boolean {
    return /[.:]/.test(key) || key === "localhost";
}

/** The server an address of the page names, if it names one. */
export function serverInHash(hash: string): string | undefined {
    const found = /^#\/s\/([^/?]+)/.exec(hash);
    if (!found) return undefined;
    try {
        const key = decodeURIComponent(found[1]).toLowerCase();
        return key === LAST ? undefined : key;
    } catch {
        return undefined;
    }
}
