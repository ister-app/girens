// A picture that is only fetched while it is in view, and in its turn.

import { onBeforeUnmount, ref, watch } from "vue";
import type { Ref } from "vue";
import { takeTurn } from "./picture-queue";
import type { Turn } from "./picture-queue";

export interface QueuedPicture {
    /** What to give the `<img>`: nothing until it is this picture's turn. */
    src: Ref<string | undefined>;
    /** Call when the `<img>` loaded or failed, to let the next one go. */
    settled: () => void;
}

/**
 * Fetches the picture at `url` once `element` is near the screen and it is
 * its turn; leaving the screen before that gives the turn up.
 */
export function useQueuedPicture(
    element: Ref<HTMLElement | undefined>,
    url: Ref<string | undefined>,
): QueuedPicture {
    const src = ref<string>();
    let turn: Turn | undefined;
    let visible = false;
    let observer: IntersectionObserver | undefined;

    function settled(): void {
        turn?.done();
        turn = undefined;
    }

    function update(): void {
        const wanted = url.value;
        if (!wanted) {
            settled();
            src.value = undefined;
            return;
        }
        if (src.value === wanted) return;
        if (visible) {
            if (turn) return;
            turn = takeTurn(wanted, () => {
                src.value = wanted;
            });
        } else if (turn && !turn.started) {
            // Scrolled past before it was fetched: others go first.
            settled();
        }
    }

    watch(url, () => {
        settled();
        src.value = undefined;
        update();
    });

    watch(
        element,
        (now) => {
            observer?.disconnect();
            if (!now) return;
            observer = new IntersectionObserver(
                (entries) => {
                    visible = entries[entries.length - 1].isIntersecting;
                    update();
                },
                { rootMargin: "300px" },
            );
            observer.observe(now);
        },
        { immediate: true, flush: "post" },
    );

    onBeforeUnmount(() => {
        observer?.disconnect();
        settled();
    });

    return { src, settled };
}
