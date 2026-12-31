// Going back to a page puts it where it was. The pages scroll within the
// frame around them, which the browser does not keep by itself.

import type { Router } from "vue-router";

/** How long a page gets to become as long as it was. */
const PATIENCE = 4000;

export function keepScroll(router: Router): void {
    const kept = new Map<number, number>();
    const position = (): number => (history.state as { position?: number } | null)?.position ?? 0;
    const page = (): HTMLElement | null => document.getElementById("page");
    let here = position();
    let round = 0;

    // Who scrolls or walks on has gone on: the page is not to jump then.
    for (const name of ["wheel", "touchstart", "keydown", "mousedown"]) {
        window.addEventListener(name, () => round++, { capture: true, passive: true });
    }

    router.beforeEach(() => {
        kept.set(here, page()?.scrollTop ?? 0);
        return true;
    });
    router.afterEach((to, from) => {
        const now = position();
        const back = now < here;
        here = now;
        const mine = ++round;
        const wanted = back && to.path !== from.path ? kept.get(now) : undefined;
        if (!wanted) return;
        const until = Date.now() + PATIENCE;
        const look = (): void => {
            if (mine !== round) return;
            const scrolls = page();
            if (scrolls && scrolls.scrollHeight - scrolls.clientHeight >= wanted) scrolls.scrollTop = wanted;
            else if (Date.now() < until) setTimeout(look, 50);
        };
        setTimeout(look, 50);
    });
}
