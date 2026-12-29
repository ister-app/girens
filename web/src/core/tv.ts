// The page as a television shows it: larger, to be read from a couch, and
// walked through with the arrows of a remote. On a television it is how the
// page is; in a browser it is something to choose, for a screen that
// stands far off.

import { ref, shallowRef } from "vue";
import type { Item } from "./pkg/girens_bridge";

const KEPT = "girens.tv";

/** The television the page runs on, when it is the application of one. */
export function televisionOf(agent: string): "webos" | "tizen" | undefined {
    if (/Web0S|webOS/i.test(agent)) return "webos";
    if (/Tizen/i.test(agent)) return "tizen";
    return undefined;
}

export const television = televisionOf(navigator.userAgent);

/**
 * What the address says about it: `?tv` shows the page as a television
 * does, `?tv=0` as a browser does. That holds for as long as the tab is
 * there: signing in comes back to an address without it.
 */
function asked(): boolean | undefined {
    try {
        const value = new URLSearchParams(location.search).get("tv");
        if (value !== null) sessionStorage.setItem(KEPT, value !== "0" && value !== "false" ? "1" : "0");
        const now = sessionStorage.getItem(KEPT);
        return now === null ? undefined : now === "1";
    } catch {
        return undefined;
    }
}

function kept(): boolean | undefined {
    try {
        const value = localStorage.getItem(KEPT);
        return value === null ? undefined : value === "1";
    } catch {
        return undefined;
    }
}

/** Whether the page shows as on a television. */
export const tv = ref(asked() ?? (television ? true : (kept() ?? false)));

function measure(): void {
    // Everything on a television follows the width of its screen: 1280 wide
    // is the page as a browser shows it.
    document.documentElement.style.setProperty("--tv-scale", String(pictureScale()));
}

function apply(): void {
    document.documentElement.toggleAttribute("data-tv", tv.value);
    measure();
}

apply();
window.addEventListener("resize", measure);

/** Shows the page as on a television from now on, in this browser, or no longer. */
export function setTv(on: boolean): void {
    tv.value = on;
    try {
        localStorage.setItem(KEPT, on ? "1" : "0");
        sessionStorage.removeItem(KEPT);
    } catch {
        // Not kept, then.
    }
    apply();
}

/** The item the remote is on, for a page that tells about it. */
export const remoteOn = shallowRef<Item>();

/**
 * How much larger than in a browser everything shows on a television: the
 * page follows the width of the screen there. Pictures are asked for in
 * that size.
 */
export function pictureScale(): number {
    if (!tv.value) return 1;
    return Math.min(3, Math.max(1, window.innerWidth / 1280));
}

/** Leaves the application, where a television has a way to: "back" on its first page. */
export function leaveApplication(): void {
    const host = window as unknown as {
        webOSSystem?: { platformBack?: () => void };
        PalmSystem?: { platformBack?: () => void };
        tizen?: { application: { getCurrentApplication(): { exit(): void } } };
    };
    // The newer name first; televisions before webOS 5 know only the other.
    if (host.webOSSystem?.platformBack) host.webOSSystem.platformBack();
    else if (host.PalmSystem?.platformBack) host.PalmSystem.platformBack();
    else if (host.tizen) host.tizen.application.getCurrentApplication().exit();
}
