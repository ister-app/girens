// Asking the core for what a page shows.

import { ref, shallowRef, watch } from "vue";
import type { Ref, ShallowRef, WatchSource } from "vue";
import { failureText } from "./bridge";

export interface Loaded<T> {
    value: ShallowRef<T | undefined>;
    loading: Ref<boolean>;
    error: Ref<string | undefined>;
    reload: () => Promise<void>;
}

/**
 * What `ask` answers, asked again whenever one of `sources` changes. What
 * was shown stays until the new answer is there.
 */
export function useLoaded<T>(ask: () => Promise<T>, sources: WatchSource[] = []): Loaded<T> {
    const value = shallowRef<T>();
    const loading = ref(true);
    const error = ref<string>();
    let asked = 0;

    async function reload(): Promise<void> {
        const mine = ++asked;
        loading.value = true;
        try {
            const answer = await ask();
            if (mine !== asked) return;
            value.value = answer;
            error.value = undefined;
        } catch (failure) {
            if (mine !== asked) return;
            console.warn(failure);
            error.value = failureText(failure);
        } finally {
            if (mine === asked) loading.value = false;
        }
    }

    watch(sources, reload, { immediate: true });
    return { value, loading, error, reload };
}
