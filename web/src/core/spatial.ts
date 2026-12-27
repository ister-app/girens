// Walking through the page with the arrows of a remote or a keyboard: an
// arrow leads to what lies nearest in its direction, as the eye expects.
// On a television this is the only way around, so the page also says where
// to start, puts the remote back where it was when a page shows again, and
// knows the keys only a remote has.

import { nextTick } from "vue";
import type { Router } from "vue-router";
import { tv } from "./tv";

export type RemoteKey =
    | "up"
    | "down"
    | "left"
    | "right"
    | "ok"
    | "back"
    | "play"
    | "pause"
    | "playPause"
    | "stop"
    | "forward"
    | "rewind"
    | "next"
    | "previous";

type Arrow = "up" | "down" | "left" | "right";

// What the remotes of televisions send, which have no name in a browser:
// 461 and 10009 are "back" on an LG and a Samsung.
const CODES: Record<number, RemoteKey> = {
    461: "back",
    10009: "back",
    415: "play",
    19: "pause",
    179: "playPause",
    10252: "playPause",
    413: "stop",
    417: "forward",
    412: "rewind",
    10233: "next",
    10232: "previous",
};

const NAMES: Record<string, RemoteKey> = {
    ArrowUp: "up",
    ArrowDown: "down",
    ArrowLeft: "left",
    ArrowRight: "right",
    Enter: "ok",
    GoBack: "back",
    BrowserBack: "back",
    MediaPlay: "play",
    MediaPause: "pause",
    MediaPlayPause: "playPause",
    MediaStop: "stop",
    MediaFastForward: "forward",
    MediaRewind: "rewind",
    MediaTrackNext: "next",
    MediaTrackPrevious: "previous",
};

/** Which key of a remote `event` is, if any. */
export function remoteKey(event: KeyboardEvent): RemoteKey | undefined {
    return CODES[event.keyCode] ?? NAMES[event.key];
}

function isArrow(key: RemoteKey): key is Arrow {
    return key === "up" || key === "down" || key === "left" || key === "right";
}

type Handler = (key: RemoteKey, event: KeyboardEvent) => boolean;
const handlers: Handler[] = [];

/**
 * Hears the keys of the remote before the page is walked with them, while
 * it shows as on a television; `true` says the key was used. Who came last
 * hears first. Gives how to stop.
 */
export function onRemoteKey(handler: Handler): () => void {
    handlers.push(handler);
    return () => {
        const at = handlers.indexOf(handler);
        if (at >= 0) handlers.splice(at, 1);
    };
}

const FOCUSABLE =
    'a[href], button, input, select, textarea, summary, [tabindex], [contenteditable=""], [contenteditable="true"]';
const TYPED = "input, textarea";
const NOT_TYPED = /^(checkbox|radio|range|button|submit|reset|file|color|image)$/;

function visible(element: Element): boolean {
    const box = element.getBoundingClientRect();
    return box.width > 0 && box.height > 0;
}

function usable(element: HTMLElement): boolean {
    // The page of a tab can be gone to for who reads it aloud; a remote
    // walks to what is in it.
    if (element.matches(':disabled, [tabindex="-1"], [aria-disabled="true"], [role=tabpanel]')) return false;
    if (element.closest('[inert], [aria-hidden="true"]')) return false;
    if (!visible(element)) return false;
    const style = getComputedStyle(element);
    // What does not take a pointer is not there to be used: what lies under
    // a menu, the buttons of a player that have gone out of sight.
    return style.visibility !== "hidden" && style.pointerEvents !== "none";
}

/** Whether text is typed into `element`. */
function typed(element: Element | null): element is HTMLInputElement | HTMLTextAreaElement {
    if (!element?.matches(TYPED)) return false;
    return element instanceof HTMLTextAreaElement || !NOT_TYPED.test((element as HTMLInputElement).type);
}

/**
 * What the remote stays in: a dialog or a player that lies over the page,
 * the one that came last, or else the page.
 */
function scope(): HTMLElement {
    const layers = document.querySelectorAll<HTMLElement>("[role=dialog], [role=alertdialog]");
    for (let index = layers.length - 1; index >= 0; index--) {
        if (visible(layers[index]) && getComputedStyle(layers[index]).visibility !== "hidden") return layers[index];
    }
    return document.body;
}

function candidates(within: HTMLElement): HTMLElement[] {
    return Array.from(within.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(usable);
}

/** What has the remote, when it is something of the page. */
function holder(): HTMLElement | undefined {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement) || active === document.body || !active.isConnected) return undefined;
    return active;
}

type Box = { left: number; top: number; right: number; bottom: number; width: number; height: number };

/**
 * Where `element` is for the arrows. The handle of a bar is a dot that
 * moves along it: it is found where its bar is (`data-tv-box`).
 */
function boxOf(element: HTMLElement): Box {
    return (element.closest("[data-tv-box]") ?? element).getBoundingClientRect();
}

/** Whether what `from` is in runs on sideways, out of view: a row of tiles. */
function inRow(from: HTMLElement, within: HTMLElement): boolean {
    for (let node = from.parentElement; node && node !== within; node = node.parentElement) {
        if (node.scrollWidth > node.clientWidth + 4 && /auto|scroll/.test(getComputedStyle(node).overflowX)) return true;
    }
    return false;
}

function group(element: HTMLElement): Element | null {
    return element.closest("[data-tv-group]");
}

/**
 * What lies nearest to `from` in the direction of `arrow`. What stands
 * straight in that direction, in the beam of `from`, goes before anything
 * that only lies that way: right of a tile is the next tile of its row,
 * never one of the row above.
 */
function nearest(from: Box, arrow: Arrow, among: HTMLElement[], self?: HTMLElement, within?: HTMLElement): HTMLElement | undefined {
    const sideways = arrow === "left" || arrow === "right";
    let best: HTMLElement | undefined;
    let bestScore = Infinity;
    let beside: HTMLElement | undefined;
    let besideScore = Infinity;
    // The menu at the side is a list: up and down stay in it, however
    // wide it opens over the page.
    const home = self ? group(self) : null;
    const list = !sideways && home?.getAttribute("data-tv-group") === "menu" ? home : undefined;
    for (const one of among) {
        if (one === self) continue;
        if (list && group(one) !== list) continue;
        const to = boxOf(one);
        const middleX = to.left + to.width / 2;
        const middleY = to.top + to.height / 2;
        let ahead: number;
        switch (arrow) {
            case "right":
                if (middleX < from.right - 1) continue;
                ahead = Math.max(0, to.left - from.right);
                break;
            case "left":
                if (middleX > from.left + 1) continue;
                ahead = Math.max(0, from.left - to.right);
                break;
            case "down":
                if (middleY < from.bottom - 1) continue;
                ahead = Math.max(0, to.top - from.bottom);
                break;
            default:
                if (middleY > from.top + 1) continue;
                ahead = Math.max(0, from.top - to.bottom);
        }
        const shared = sideways
            ? Math.min(from.bottom, to.bottom) - Math.max(from.top, to.top)
            : Math.min(from.right, to.right) - Math.max(from.left, to.left);
        const least = (sideways ? Math.min(from.height, to.height) : Math.min(from.width, to.width)) * 0.25;
        const aside = sideways
            ? Math.abs(middleY - (from.top + from.height / 2))
            : Math.abs(middleX - (from.left + from.width / 2));
        if (shared > least) {
            const score = ahead + aside * 0.15;
            if (score < bestScore) {
                best = one;
                bestScore = score;
            }
        } else {
            // Not out of the menu at the side into the page, or the other
            // way, for something that only happens to lie further up or down.
            if (self && group(one) !== home) continue;
            const score = ahead + aside * 2;
            if (score < besideScore) {
                beside = one;
                besideScore = score;
            }
        }
    }
    if (best || !beside) return best;
    // At the end of a row nothing is to the right of it.
    if (self && sideways && within && inRow(self, within)) return undefined;
    return beside;
}

let last: Box | undefined;
/** What had the remote last in each part of the page. */
const left = new WeakMap<Element, HTMLElement>();

/**
 * Where the remote comes into another part of the page than it was in: a
 * menu at the page that shows, any part where it was left, and only the
 * first time at what lies nearest.
 */
function into(to: HTMLElement, from: HTMLElement, arrow: Arrow): HTMLElement {
    const part = group(to);
    if (part && part !== group(from)) {
        if (part.getAttribute("data-tv-group") === "menu") {
            const shown = part.querySelector<HTMLElement>('[aria-current="page"]');
            if (shown && usable(shown)) return shown;
        }
        const before = left.get(part);
        return before && before.isConnected && usable(before) ? before : to;
    }
    // A row of tiles moves under the remote, so what lies straight above or
    // below a tile says little: the remote comes into a row where it left
    // it, or at its first tile in view.
    const row = to.closest("[data-tv-row]");
    if (row && (arrow === "up" || arrow === "down") && row !== from.closest("[data-tv-row]")) {
        const before = left.get(row);
        if (before && before.isConnected && usable(before)) return before;
        const edge = row.getBoundingClientRect().left;
        return candidates(row as HTMLElement).find((one) => one.getBoundingClientRect().left >= edge - 2) ?? to;
    }
    return to;
}

/**
 * What a page names as where the remote starts (`data-tv-start`): that
 * itself, or the first thing in it when it is a part of the page.
 */
function startNamed(page: HTMLElement): HTMLElement | undefined {
    for (const one of Array.from(page.querySelectorAll<HTMLElement>("[data-tv-start]"))) {
        if (one.matches(FOCUSABLE)) {
            if (usable(one)) return one;
        } else {
            const first = candidates(one)[0];
            if (first) return first;
        }
    }
    return undefined;
}

/** What a page says the remote starts on, or else the first thing of it. */
function start(within: HTMLElement): HTMLElement | undefined {
    const page = within === document.body ? (document.getElementById("page") ?? within) : within;
    return startNamed(page) ?? candidates(page)[0] ?? (page === within ? undefined : candidates(within)[0]);
}

/** The thing of `among` that lies nearest to where the remote was last. */
function nearby(among: HTMLElement[]): HTMLElement | undefined {
    if (!last) return undefined;
    const x = last.left + last.width / 2;
    const y = last.top + last.height / 2;
    let best: HTMLElement | undefined;
    let bestScore = Infinity;
    for (const one of among) {
        const box = one.getBoundingClientRect();
        const score = Math.hypot(box.left + box.width / 2 - x, box.top + box.height / 2 - y);
        if (score < bestScore) {
            best = one;
            bestScore = score;
        }
    }
    return best;
}

/**
 * Brings `element` in view. A row of tiles moves under the remote: the tile
 * it is on is the first in view, as long as the row goes on. A page keeps
 * what the remote is on in its middle, so that the eye stays where it is;
 * one with `data-tv-pivot="start"` brings the row it is in to its top.
 */
function reveal(element: HTMLElement): void {
    const row = element.closest<HTMLElement>("[data-tv-row]");
    for (let node = element.parentElement; node && node !== document.documentElement; node = node.parentElement) {
        const wide = node.scrollWidth > node.clientWidth + 1;
        const high = node.scrollHeight > node.clientHeight + 1;
        if (!wide && !high) continue;
        const style = getComputedStyle(node);
        const box = node.getBoundingClientRect();
        if (wide && /auto|scroll/.test(style.overflowX)) {
            const pad = parseFloat(style.scrollPaddingLeft) || parseFloat(style.paddingLeft) || 0;
            node.scrollLeft += element.getBoundingClientRect().left - box.left - pad;
        }
        if (high && /auto|scroll/.test(style.overflowY)) {
            const whole = row && row !== node && node.contains(row) ? row : element;
            let at = whole.getBoundingClientRect();
            if (node.dataset.tvPivot === "start") {
                node.scrollTop += at.top - box.top - (parseFloat(style.scrollPaddingTop) || 0);
                continue;
            }
            if (at.height > box.height) at = element.getBoundingClientRect();
            const to = node.scrollTop + at.top + at.height / 2 - (box.top + box.height / 2);
            // The head of a page stays whole while the remote is in it.
            node.scrollTop = to < box.height * 0.3 ? 0 : to;
        }
    }
}

const ARMED = "data-tv-armed";
const EDITING = "data-tv-editing";

/**
 * A field the remote comes on is not typed in yet: a television would put
 * its keyboard over the page for every field that is passed. OK starts it.
 */
function arm(element: HTMLElement): void {
    if (!tv.value || !typed(element) || element.readOnly) return;
    element.readOnly = true;
    element.setAttribute(ARMED, "");
}

function edit(element: HTMLInputElement | HTMLTextAreaElement): void {
    element.readOnly = false;
    element.removeAttribute(ARMED);
    element.setAttribute(EDITING, "");
}

function disarm(element: Element): void {
    if (element.hasAttribute(ARMED)) (element as HTMLInputElement).readOnly = false;
    element.removeAttribute(ARMED);
    element.removeAttribute(EDITING);
}

/** What has the remote now, to give it back later with [`give`]. */
export function remoteHolder(): HTMLElement | undefined {
    return holder();
}

/** Gives the remote to `element`. */
export function give(element: HTMLElement): void {
    arm(element);
    element.focus({ preventScroll: true });
    if (tv.value) reveal(element);
    else element.scrollIntoView({ block: "nearest", inline: "nearest" });
    last = element.getBoundingClientRect();
}

/** Whether what has the remote uses `arrow` itself. */
function keeps(active: HTMLElement, arrow: Arrow): boolean {
    if (active.closest('[role=menu], [role=listbox], [data-keys="own"]')) return true;
    const sideways = arrow === "left" || arrow === "right";
    if (typed(active)) {
        if (active.hasAttribute(ARMED)) return false;
        // Within the text, until its end is reached.
        let from: number | null = null;
        let to: number | null = null;
        try {
            from = active.selectionStart;
            to = active.selectionEnd;
        } catch {
            // A field that does not tell where the cursor is.
        }
        if (from === null || to === null) return sideways;
        if (arrow === "left" || arrow === "up") {
            if (from !== 0 || to !== 0) return sideways || active instanceof HTMLTextAreaElement;
            return false;
        }
        const end = active.value.length;
        if (from !== end) return sideways || active instanceof HTMLTextAreaElement;
        return false;
    }
    const upright = active.getAttribute("aria-orientation") === "vertical";
    if (active.matches("[role=slider], input[type=range]")) return sideways !== upright;
    // Tabs of which one can be gone to and the arrows choose among them.
    const tabs = active.matches("[role=tab], [role=radio]") ? active.closest("[role=tablist], [role=radiogroup]") : null;
    if (tabs?.querySelector('[role=tab][tabindex="-1"], [role=radio][tabindex="-1"]')) {
        return sideways !== (tabs.getAttribute("aria-orientation") === "vertical");
    }
    return false;
}

function consume(event: Event): void {
    event.preventDefault();
    event.stopPropagation();
}

let settling = 0;

/** Gives up putting the remote somewhere: the user did it. */
function unsettle(): void {
    settling++;
}

function walk(arrow: Arrow, event: KeyboardEvent): void {
    const active = holder();
    if (active && keeps(active, arrow)) return;
    consume(event);
    unsettle();
    const within = scope();
    const among = candidates(within);
    let to: HTMLElement | undefined;
    if (active && within.contains(active) && visible(active)) {
        to = nearest(boxOf(active), arrow, among, active, within);
        if (to) to = into(to, active, arrow);
    } else {
        to = nearby(among) ?? start(within);
    }
    if (to) give(to);
}

/** A layer of the library that closes on Escape: a menu, a dialog. */
function closable(): boolean {
    return !!document.querySelector('[role=menu][data-state=open], [role=listbox][data-state=open], [role=dialog][data-state=open], [role=alertdialog][data-state=open]');
}

function escape(): void {
    const target = holder() ?? document.body;
    target.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", keyCode: 27, bubbles: true, cancelable: true }));
}

let leave: () => void = () => {};

/** A layer with keys of its own, that is in view. */
function ownKeys(): Element | undefined {
    return Array.from(document.querySelectorAll('[data-keys="own"]')).find(visible);
}

let held: { element: HTMLElement; timer: ReturnType<typeof setTimeout>; fired: boolean } | undefined;

function ok(event: KeyboardEvent): void {
    const active = holder();
    if (!active) return;
    if (typed(active)) {
        if (active.hasAttribute(ARMED)) {
            consume(event);
            edit(active);
            // Leaving and coming back raises the keyboard of the television.
            active.blur();
            active.focus({ preventScroll: true });
        }
        return;
    }
    if (active.matches("input[type=checkbox], input[type=radio]")) {
        consume(event);
        if (!event.repeat) active.click();
        return;
    }
    // Where holding OK does something else than pressing it, the press
    // counts when the key is let go.
    if (!active.closest("[data-tv-hold]")) return;
    consume(event);
    if (event.repeat || held) return;
    const mine = {
        element: active,
        fired: false,
        timer: setTimeout(() => {
            mine.fired = true;
            active.dispatchEvent(new CustomEvent("tv-hold", { bubbles: true }));
        }, 550),
    };
    held = mine;
}

function released(event: KeyboardEvent): void {
    if (!held || remoteKey(event) !== "ok") return;
    const { element, timer, fired } = held;
    held = undefined;
    clearTimeout(timer);
    consume(event);
    if (!fired && document.activeElement === element) element.click();
}

function onTelevision(key: RemoteKey | undefined, event: KeyboardEvent): void {
    const active = holder();
    // A printable key on a field that waits for OK is typing all the same.
    if (active && typed(active) && active.hasAttribute(ARMED) && event.key.length === 1) edit(active);
    let pressed = key;
    if (!pressed) {
        if (event.key === "Escape") pressed = "back";
        else if (event.key === "Backspace" && !(active && typed(active) && !active.hasAttribute(ARMED))) pressed = "back";
        else return;
    }
    const own = ownKeys();
    if (pressed === "back") {
        if (active && typed(active) && active.hasAttribute(EDITING)) {
            consume(event);
            active.removeAttribute(EDITING);
            arm(active);
            return;
        }
        // What closes on Escape hears Escape, whatever the remote calls it.
        if (closable() || own) {
            if (event.key === "Escape") return;
            consume(event);
            escape();
            return;
        }
    } else if (own) {
        return;
    }
    for (let index = handlers.length - 1; index >= 0; index--) {
        if (handlers[index](pressed, event)) {
            consume(event);
            return;
        }
    }
    if (isArrow(pressed)) walk(pressed, event);
    else if (pressed === "ok") ok(event);
    else if (pressed === "back") {
        consume(event);
        leave();
    }
}

/** In a browser: the arrows walk on from what the keyboard is on, and scroll as ever otherwise. */
function onPage(key: RemoteKey, event: KeyboardEvent): void {
    if (!isArrow(key)) return;
    const active = holder();
    if (!active || ownKeys()) return;
    try {
        if (!active.matches(":focus-visible")) return;
    } catch {
        return;
    }
    if (active.closest("input, textarea, select, [contenteditable], [role=menu], [role=listbox], [role=slider], [role=tablist], [role=radiogroup]")) return;
    const within = scope();
    if (!within.contains(active)) return;
    const to = nearest(boxOf(active), key, candidates(within), active, within);
    if (!to) return;
    consume(event);
    give(to);
}

function onKey(event: KeyboardEvent): void {
    if (event.altKey || event.ctrlKey || event.metaKey || event.isComposing) return;
    const key = remoteKey(event);
    if (tv.value) onTelevision(key, event);
    else if (key) onPage(key, event);
}

/** The name the thing that has the remote goes by, to find it again on the page. */
function nameOf(element: HTMLElement | undefined): string | undefined {
    const page = document.getElementById("page");
    if (!element || !page?.contains(element)) return undefined;
    const rows = Array.from(page.querySelectorAll("[data-tv-row]"));
    const row = rows.indexOf(element.closest("[data-tv-row]") as Element);
    const key = element.getAttribute("data-tv-key") ?? element.getAttribute("href");
    if (key) return JSON.stringify({ row, key });
    return JSON.stringify({ row, index: candidates(page).indexOf(element) });
}

function named(name: string): HTMLElement | undefined {
    const page = document.getElementById("page");
    if (!page) return undefined;
    const { row, key, index } = JSON.parse(name) as { row: number; key?: string; index?: number };
    if (key === undefined) return index === undefined ? undefined : candidates(page)[index];
    const found = Array.from(page.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
        (one) => (one.getAttribute("data-tv-key") ?? one.getAttribute("href")) === key && usable(one),
    );
    // The same item can be in more than one row.
    const rows = Array.from(page.querySelectorAll("[data-tv-row]"));
    return found.find((one) => rows.indexOf(one.closest("[data-tv-row]") as Element) === row) ?? found[0];
}

/**
 * Gives the remote to what `find` gives, as soon as it is on the page:
 * pages fill while they are asked for. Stops when the user moved the
 * remote, or after `patience` milliseconds.
 */
function settle(find: () => HTMLElement | undefined, patience: number): void {
    const mine = ++settling;
    const until = Date.now() + patience;
    const look = (): void => {
        if (mine !== settling || !tv.value) return;
        const found = find();
        if (found) give(found);
        else if (Date.now() < until) setTimeout(look, 80);
    };
    // Not before the page that was asked for is the one that shows.
    void nextTick(() => setTimeout(look, 0));
}

/**
 * Puts the remote where a page that has just come on screen starts: on
 * what it names, or on its first thing once all of it is there.
 */
export function settleStart(): void {
    if (!tv.value) return;
    const since = Date.now();
    settle(() => {
        const within = scope();
        const page = within === document.body ? (document.getElementById("page") ?? within) : within;
        const named = startNamed(page);
        if (named) return named;
        // Not on a row that happened to answer first: on the first there is.
        if (page.querySelector('[aria-busy="true"]') && Date.now() - since < 2500) return undefined;
        return candidates(page)[0];
    }, 6000);
}

/**
 * Starts hearing the keys. `router` is asked to go back, and `out` is what
 * "back" does where there is nothing to go back to.
 */
export function startSpatial(router: Router, out: () => void): void {
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("keyup", released, true);
    document.addEventListener("focusout", (event) => disarm(event.target as Element), true);
    // What had the remote on the page itself, under any menu or dialog. A
    // menu that closes hands the remote to the button that opened it; on
    // a television that button is not shown, and the remote would be
    // nowhere. Then it goes back to where it was on the page.
    let onPage: HTMLElement | undefined;
    document.addEventListener("focusout", () => {
        if (!tv.value) return;
        setTimeout(() => {
            if (holder() || !onPage || scope() !== document.body) return;
            if (document.querySelector("[role=menu], [role=listbox]")) return;
            if (onPage.isConnected && usable(onPage)) give(onPage);
        }, 80);
    });
    document.addEventListener("focusin", (event) => {
        if (!(event.target instanceof HTMLElement)) return;
        if (!event.target.closest("[role=menu], [role=listbox], [role=dialog], [role=alertdialog]")) onPage = event.target;
        last = event.target.getBoundingClientRect();
        const part = group(event.target);
        if (part) left.set(part, event.target);
        const row = event.target.closest("[data-tv-row]");
        if (row) left.set(row, event.target);
    });

    leave = () => {
        const state = history.state as { back?: unknown } | null;
        if (state?.back != null) router.back();
        else out();
    };

    // What had the remote on each page gone through, by its place in the
    // history: going back puts it there again.
    const memory = new Map<number, string>();
    const position = (): number => (history.state as { position?: number } | null)?.position ?? 0;
    let here = position();
    router.beforeEach(() => {
        const name = nameOf(holder());
        if (name) memory.set(here, name);
        else memory.delete(here);
        return true;
    });
    router.afterEach((to, from) => {
        const now = position();
        const back = now < here;
        here = now;
        if (!tv.value) return;
        // The same page with another question (a search that is typed)
        // leaves the remote where it is.
        if (to.path === from.path) return;
        const name = back ? memory.get(now) : undefined;
        if (!back) memory.delete(now);
        if (name) {
            const since = Date.now();
            settle(() => named(name) ?? (Date.now() - since > 3000 ? start(scope()) : undefined), 6000);
        } else settleStart();
    });
}
