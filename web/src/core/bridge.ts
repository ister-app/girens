// The core of Girens, the same one the other applications use, started
// once in this page.

import init, { Bridge } from "@/core/pkg/girens_bridge";
import type { BridgeFailure } from "./pkg/girens_bridge";
import { televisionOf } from "./tv";
import { host } from "./host";
import { connectPlayer } from "./player-engine";
import { played } from "./plays";
import { wantedLanguages } from "@/i18n";

export type * from "./pkg/girens_bridge";
export { onEvent } from "./host";

let started: Promise<Bridge> | undefined;
let current: Bridge | undefined;

/** A name servers show for this browser: `Firefox (Linux)`, or `LG webOS`. */
function deviceName(): string {
    const agent = navigator.userAgent;
    // A television is no browser to who looks at the list of devices.
    const television = televisionOf(agent);
    if (television) return television === "webos" ? "LG webOS" : "Samsung Tizen";
    const browser =
        /Edg\//.test(agent) ? "Edge"
        : /Firefox\//.test(agent) ? "Firefox"
        : /Chrome\//.test(agent) ? "Chrome"
        : /Safari\//.test(agent) ? "Safari"
        : "Browser";
    const system =
        /Android/.test(agent) ? "Android"
        : /iPhone|iPad/.test(agent) ? "iOS"
        : /Windows/.test(agent) ? "Windows"
        : /Mac OS X/.test(agent) ? "macOS"
        : /Linux/.test(agent) ? "Linux"
        : "";
    return system ? `${browser} (${system})` : browser;
}

const AS_IT_IS = "girens.tv.as-it-is";

/**
 * Where it is known what plays, media plays as it is from the first time
 * on: the player is handed nothing it does not play, and what a server
 * converts has lost its resolution, its HDR and its surround sound. Set
 * once, so that who turns it off keeps it off.
 */
async function preferAsItIs(bridge: Bridge): Promise<void> {
    if (!played()) return;
    try {
        if (localStorage.getItem(AS_IT_IS)) return;
        await bridge.setSetting("play-media-direct", "true");
        localStorage.setItem(AS_IT_IS, "1");
    } catch (failure) {
        console.warn("Could not prefer media as it is:", failure);
    }
}

/** Starts the core, once; every later call gives the same one. */
export function startBridge(): Promise<Bridge> {
    started ??= (async () => {
        await init();
        const bridge = Bridge.start(
            {
                configDir: "/girens/config",
                cacheDir: "/girens/cache",
                version: __APP_VERSION__,
                deviceName: deviceName(),
                languages: wantedLanguages(),
            },
            host,
        );
        connectPlayer(bridge);
        await bridge.prepare();
        await preferAsItIs(bridge);
        current = bridge;
        return bridge;
    })();
    return started;
}

/** The core, once [`startBridge`] is done. */
export function bridge(): Bridge {
    if (!current) throw new Error("the core has not started yet");
    return current;
}

/** What kind of failure `error` is, when the core threw it. */
export function failureKind(error: unknown): BridgeFailure["kind"] | undefined {
    return error instanceof Error ? (error as Partial<BridgeFailure>).kind : undefined;
}

/** What to tell about `error`. */
export function failureText(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
}
