// Who is signed in and to which server, and the way there: starting,
// signing in, choosing a server.

import { defineStore } from "pinia";
import { computed, ref, shallowRef } from "vue";
import { bridge, failureKind, failureText, startBridge } from "@/core/bridge";
import type {
    Account,
    BrowserLogin,
    ComicLibrary,
    PhotoConfig,
    Section,
    ServerChoice,
    ServerInfo,
} from "@/core/bridge";
import { useToasts } from "./toasts";

export type Stage =
    | { is: "starting" }
    | { is: "failed"; reason: string }
    | { is: "signIn" }
    | { is: "waiting"; login: BrowserLogin }
    | { is: "chooseServer"; servers: ServerChoice[] }
    /** The servers that are signed in to, to open one. */
    | { is: "servers" }
    | { is: "connected" };

export const useSession = defineStore("session", () => {
    const toasts = useToasts();

    const stage = shallowRef<Stage>({ is: "starting" });
    const busy = ref(false);
    const accounts = ref<Account[]>([]);
    const reachable = ref<Record<string, boolean>>({});
    const server = shallowRef<ServerInfo>();
    const sections = ref<Section[]>([]);
    const comicLibraries = ref<ComicLibrary[]>([]);
    const photoConfig = shallowRef<PhotoConfig>();
    const admin = ref(false);
    /** Goes up when something changed that pages show, so that they ask again. */
    const version = ref(0);
    /** Whether the last start ended on a server that did not answer. */
    let unreachable = false;
    let waiting = 0;

    const account = computed(() => accounts.value.find((one) => one.active));
    const connected = computed(() => stage.value.is === "connected");
    const isIster = computed(() => account.value?.kind === "ister");

    /** Does `work` and tells the user when it fails; whether it went well. */
    async function guarded(work: () => Promise<unknown>): Promise<boolean> {
        try {
            await work();
            return true;
        } catch (error) {
            console.warn(error);
            toasts.show(failureText(error));
            return false;
        }
    }

    async function loadAccounts(): Promise<void> {
        try {
            accounts.value = await bridge().accounts();
        } catch {
            accounts.value = [];
        }
    }

    /** The address to ask a server at, as the core makes it of what was typed. */
    function addressOf(typed: string): string {
        const address = typed.trim().replace(/\/+$/, "");
        if (address.includes("://")) return address;
        const host = address.replace(/^\[([^\]]*)\].*$/, "$1").split(/[/:]/)[0].toLowerCase();
        const atHome =
            !host.includes(".") ||
            /^\d+(\.\d+){3}$/.test(host) ||
            [".local", ".lan", ".internal", ".home.arpa"].some((ending) => host.endsWith(ending));
        return `${atHome ? "http" : "https"}://${address}`;
    }

    function checkReachable(): void {
        reachable.value = {};
        for (const one of accounts.value) {
            // Asked without reading the answer: a server need not let this
            // page read its front page to be there. Any answer counts.
            const url = one.serverUrl ? addressOf(one.serverUrl) : "https://plex.tv/api/v2/ping";
            fetch(url, { mode: "no-cors", cache: "no-store", signal: AbortSignal.timeout(6000) })
                .then(
                    () => true,
                    () => false,
                )
                .then((answers) => {
                    reachable.value = { ...reachable.value, [one.id]: answers };
                });
        }
    }

    function forget(): void {
        server.value = undefined;
        sections.value = [];
        comicLibraries.value = [];
        photoConfig.value = undefined;
        admin.value = false;
    }

    async function nowConnected(): Promise<void> {
        const info = await bridge()
            .server()
            .catch(() => undefined);
        if (!info) return chooseOrSignIn();
        forget();
        await loadAccounts();
        server.value = info;
        const core = bridge();
        const [libraries, comics, photos, isAdmin] = await Promise.all([
            core.sections().catch(() => []),
            core.comicLibraries().catch(() => []),
            core.photoConfig().catch(() => undefined),
            core.isAdmin().catch(() => false),
        ]);
        sections.value = libraries;
        comicLibraries.value = comics;
        photoConfig.value = photos;
        admin.value = isAdmin;
        version.value++;
        stage.value = { is: "connected" };
    }

    async function chooseOrSignIn(): Promise<void> {
        const servers = await bridge()
            .servers()
            .catch(() => []);
        await loadAccounts();
        if (servers.length === 1) return connect(servers[0].id);
        if (servers.length > 0) stage.value = { is: "chooseServer", servers };
        else if (accounts.value.length > 0) {
            stage.value = { is: "servers" };
            checkReachable();
        } else stage.value = { is: "signIn" };
    }

    async function start(): Promise<void> {
        unreachable = false;
        try {
            await loadAccounts();
            if (!accounts.value.some((one) => one.active)) {
                stage.value = accounts.value.length ? { is: "servers" } : { is: "signIn" };
                if (accounts.value.length) checkReachable();
                return;
            }
            await bridge().restoreAccount();
            if (await bridge().connectStoredServer()) return await nowConnected();
        } catch (error) {
            if (failureKind(error) === "network") {
                toasts.show(failureText(error));
                unreachable = true;
                return toOverview();
            }
            // Choosing or signing in again is what is left.
        }
        await chooseOrSignIn();
    }

    /** Starts the core and goes to where the user left off. */
    async function boot(): Promise<void> {
        try {
            await startBridge();
        } catch (error) {
            console.error(error);
            stage.value = { is: "failed", reason: failureText(error) };
            return;
        }
        // The provider of an Ister server sent the browser back here.
        const here = location.href;
        if (bridge().isIsterPageLogin(here)) {
            history.replaceState(null, "", location.pathname + location.hash);
            try {
                const go = await bridge().finishIsterPageLogin(here);
                if (go) {
                    location.assign(go);
                    return;
                }
                return await nowConnected();
            } catch (error) {
                toasts.show(failureText(error));
            }
        }
        await start();
    }

    async function connect(id: string): Promise<void> {
        busy.value = true;
        const done = await guarded(() => bridge().connectServer(id));
        busy.value = false;
        if (done) await nowConnected();
    }

    async function toOverview(): Promise<void> {
        await loadAccounts();
        stage.value = accounts.value.length ? { is: "servers" } : { is: "signIn" };
        if (accounts.value.length) checkReachable();
    }

    /** Where going back from the overview or from adding a server leads. */
    const behindOverview = computed<Stage | undefined>(() => {
        const now = stage.value.is;
        if (now === "servers") return server.value ? { is: "connected" } : undefined;
        if (now === "signIn" && accounts.value.length) return { is: "servers" };
        if (now === "chooseServer") {
            if (server.value) return { is: "connected" };
            return accounts.value.length > 1 ? { is: "servers" } : undefined;
        }
        return undefined;
    });

    function leaveOverview(): void {
        if (behindOverview.value) stage.value = behindOverview.value;
    }

    function addServer(): void {
        stage.value = { is: "signIn" };
    }

    async function openAccount(one: Account): Promise<void> {
        if (one.active && server.value) {
            stage.value = { is: "connected" };
            return;
        }
        stage.value = { is: "starting" };
        forget();
        await guarded(() => bridge().switchAccount(one.id));
        await start();
        // An Ister server that answers but lets nobody in: the sign-in to
        // it ran out, and signing in again is what opens it.
        const ended = (stage.value as Stage).is;
        if (ended === "servers" && !unreachable && one.kind === "ister" && one.serverUrl) {
            await signInIster(one.serverUrl);
        }
    }

    async function removeAccount(one: Account): Promise<void> {
        if (one.active) forget();
        await guarded(() => bridge().removeAccount(one.id));
        await toOverview();
    }

    async function signInPlex(): Promise<void> {
        const mine = ++waiting;
        // Opened at the click, or the browser holds it back as a pop-up.
        const page = window.open("about:blank", "_blank");
        await guarded(async () => {
            const login = await bridge().startPlexLogin();
            stage.value = { is: "waiting", login };
            if (page) page.location.href = login.url;
            while (!(await bridge().finishPlexLogin())) {
                await new Promise((done) => setTimeout(done, 2000));
                if (mine !== waiting) return;
            }
            page?.close();
            await chooseOrSignIn();
        });
        if (mine === waiting && stage.value.is === "waiting") stage.value = { is: "signIn" };
    }

    async function signInIster(address: string): Promise<void> {
        busy.value = true;
        await guarded(async () => {
            // The provider sends the browser back to this page.
            const redirect = location.origin + location.pathname;
            const url = await bridge().startIsterPageLogin(address.trim(), redirect);
            location.assign(url);
        });
        busy.value = false;
    }

    async function connectWithToken(url: string, token: string): Promise<void> {
        busy.value = true;
        const done = await guarded(() => bridge().connectUrl(url.trim(), token.trim()));
        busy.value = false;
        if (done) await nowConnected();
    }

    async function signInWithPassword(login: string, password: string, code: string): Promise<void> {
        busy.value = true;
        const done = await guarded(() => bridge().plexPasswordLogin(login.trim(), password, code.trim()));
        busy.value = false;
        if (done) await chooseOrSignIn();
    }

    async function cancelSignIn(): Promise<void> {
        waiting++;
        stage.value = { is: "signIn" };
        await guarded(() => bridge().cancelLogin());
    }

    /** To the list of servers of the account, to use another. */
    async function otherServer(): Promise<void> {
        const servers = await bridge()
            .servers()
            .catch(() => []);
        if (servers.length) stage.value = { is: "chooseServer", servers };
    }

    async function signOut(): Promise<void> {
        if (account.value) await removeAccount(account.value);
    }

    /** Something on the server changed that pages show. */
    function changed(): void {
        version.value++;
    }

    async function reloadSections(): Promise<void> {
        sections.value = await bridge()
            .sections()
            .catch(() => sections.value);
    }

    return {
        stage,
        busy,
        accounts,
        account,
        reachable,
        server,
        sections,
        comicLibraries,
        photoConfig,
        admin,
        version,
        connected,
        isIster,
        behindOverview,
        guarded,
        boot,
        connect,
        toOverview,
        leaveOverview,
        addServer,
        openAccount,
        removeAccount,
        signInPlex,
        signInIster,
        connectWithToken,
        signInWithPassword,
        cancelSignIn,
        otherServer,
        signOut,
        changed,
        reloadSections,
        nowConnected,
    };
});
