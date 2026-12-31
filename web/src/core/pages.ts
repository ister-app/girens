// A long list that comes in pages: it is as long as it is from the start,
// and what is on a place is asked for once that place comes in view.

import { ref, shallowRef } from "vue";
import type { Ref, ShallowRef } from "vue";
import { failureText } from "./bridge";

export interface Pages<T> {
    /** As long as the list, with nothing on the places that are not there yet; `undefined` until its length is known. */
    items: ShallowRef<(T | undefined)[] | undefined>;
    /** What went wrong with the first page: there is nothing to show then. */
    error: Ref<string | undefined>;
    /** Asks for what is on the places from `first` to `last`, unless that was done. */
    want: (first: number, last: number) => void;
    /** Starts over. With `quietly` what shows stays until the new state of it is there. */
    restart: (quietly?: boolean) => Promise<void>;
    /** Forgets everything, as when another list is about to come. */
    clear: () => void;
}

export function usePages<T>(
    ask: (offset: number, size: number) => Promise<{ items: T[]; total: number }>,
    size: number,
): Pages<T> {
    const items = shallowRef<(T | undefined)[]>();
    const error = ref<string>();
    let asked = new Set<number>();
    let round = 0;

    /** The list with a page on its places, and as long as that page says. */
    function put(known: (T | undefined)[] | undefined, page: number, found: { items: T[]; total: number }): (T | undefined)[] {
        const offset = page * size;
        const end = offset + found.items.length;
        // A page that is not full is the last, whatever the server counted.
        const total = found.items.length < size ? Math.min(end, known?.length ?? end) : Math.max(found.total, end);
        const list = known ? known.slice(0, total) : [];
        while (list.length < total) list.push(undefined);
        for (let index = 0; index < found.items.length && offset + index < total; index++) list[offset + index] = found.items[index];
        return list;
    }

    async function fetch(page: number): Promise<void> {
        const mine = round;
        asked.add(page);
        try {
            const found = await ask(page * size, size);
            if (mine === round) items.value = put(items.value, page, found);
        } catch (failure) {
            console.warn(failure);
            // Asked again once it comes in view again.
            if (mine === round) asked.delete(page);
        }
    }

    function want(first: number, last: number): void {
        const known = items.value;
        if (!known) return;
        for (let page = Math.floor(first / size); page <= Math.floor(Math.min(last, known.length - 1) / size); page++) {
            if (!asked.has(page)) void fetch(page);
        }
    }

    function clear(): void {
        round++;
        asked = new Set();
        items.value = undefined;
        error.value = undefined;
    }

    async function restart(quietly = false): Promise<void> {
        const before = quietly && items.value ? [...asked].filter((page) => page > 0) : [];
        if (!quietly) clear();
        const mine = ++round;
        const now = new Set([0]);
        asked = now;
        try {
            const first = await ask(0, size);
            if (mine !== round) return;
            let list = put(undefined, 0, first);
            // What was there is there again at once, wherever the user is.
            const again = await Promise.all(
                before
                    .filter((page) => page * size < list.length)
                    .map(async (page) => ({ page, found: await ask(page * size, size).catch(() => undefined) })),
            );
            if (mine !== round) return;
            for (const { page, found } of again) {
                if (!found) continue;
                list = put(list, page, found);
                now.add(page);
            }
            items.value = list;
            error.value = undefined;
        } catch (failure) {
            if (mine !== round) return;
            console.warn(failure);
            asked = new Set();
            if (quietly && items.value) return;
            error.value = failureText(failure);
        }
    }

    return { items, error, want, restart, clear };
}
