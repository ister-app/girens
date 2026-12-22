// What plays elsewhere on the server, and the devices that can be played on.

import { defineStore } from "pinia";
import { computed, shallowRef } from "vue";
import { bridge, onEvent } from "@/core/bridge";
import type { RemoteState } from "@/core/bridge";

export const useRemote = defineStore("remote", () => {
    const state = shallowRef<RemoteState>();

    async function refresh(): Promise<void> {
        try {
            state.value = await bridge().remoteState();
        } catch {
            state.value = undefined;
        }
    }

    /** Has the store hear the core. Called once, when it started. */
    function listen(): void {
        onEvent((event) => {
            if (event.type === "remoteChanged") void refresh();
        });
    }

    const others = computed(() => state.value?.sessions.filter((one) => !one.own) ?? []);
    const devices = computed(() => state.value?.devices.filter((one) => !one.own && one.online) ?? []);

    return { state, others, devices, refresh, listen };
});
