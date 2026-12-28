// What plays elsewhere on the server, and what there is to play on instead
// of this page: the other players of the user that are on. A player that
// is chosen, or a session whose controls were taken, is steered: the core
// shows it as the player here, and has the buttons of the player done there.

import { defineStore } from "pinia";
import { computed, shallowRef } from "vue";
import { bridge, onEvent } from "@/core/bridge";
import type { RemoteState } from "@/core/bridge";
import { usePlayer } from "./player";
import { useSession } from "./session";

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
    const targets = computed(() => state.value?.targets ?? []);
    /** What plays in place of this page, if anything does. */
    const target = computed(() => targets.value.find((one) => one.chosen));
    /** The session whose player is steered from here, while it plays something. */
    const steered = computed(() => {
        const id = state.value?.steered;
        return id === undefined ? undefined : state.value?.sessions.find((one) => one.id === id);
    });
    const steers = computed(() => state.value?.steers ?? false);
    /**
     * The name of where what the player shows plays, when that is not here:
     * what was chosen to play on, or the player of a session whose controls
     * were taken.
     */
    const elsewhere = computed(() => {
        if (target.value) return target.value.name;
        return steered.value ? (steered.value.deviceName ?? steered.value.userName) : undefined;
    });

    async function act(work: () => Promise<unknown>): Promise<boolean> {
        const done = await useSession().guarded(work);
        await refresh();
        return done;
    }

    /** Takes the controls of a session, and shows it in the player once it is there. */
    async function steer(id: string): Promise<void> {
        const player = usePlayer();
        if (state.value?.steered === id && player.playing) {
            player.open = true;
            return;
        }
        // Before it is asked: what it plays may be told before the answer is there.
        player.openWhenStarted(true);
        if (!(await act(() => bridge().steer(id)))) player.openWhenStarted(false);
    }

    return {
        state,
        others,
        targets,
        target,
        steered,
        steers,
        elsewhere,
        refresh,
        listen,
        act,
        steer,
        /** Plays on a target from here on. */
        connect: (id: string) => act(() => bridge().playOnTarget(id)),
        /** Lets go of what plays elsewhere, which goes on there. */
        disconnect: () => act(() => bridge().leaveThere()),
        /** Has what plays elsewhere go on in this page. */
        continueHere: () => act(() => bridge().playHere()),
    };
});
