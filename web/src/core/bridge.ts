// The core of Girens, the same one the other applications use, started
// once in this page.

import init, { Bridge } from "./pkg/girens_bridge";
import type { BridgeFailure } from "./pkg/girens_bridge";
import { host } from "./host";
import { connectPlayer } from "./player-engine";
import { wantedLanguages } from "@/i18n";

export type * from "./pkg/girens_bridge";
export { onEvent } from "./host";

let started: Promise<Bridge> | undefined;
let current: Bridge | undefined;

/** A name servers show for this browser: `Firefox on Linux`. */
function deviceName(): string {
    const agent = navigator.userAgent;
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
