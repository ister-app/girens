// Who is signed in and to which server, and the way there: starting,
// signing in, choosing a server.

import { defineStore } from "pinia";
import { computed, ref, shallowRef, watch } from "vue";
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
import { KEPT } from "@/core/host";
import { LAST, addressOf, keyOf, serverInHash } from "@/core/server-key";
import { television } from "@/core/tv";
import { t } from "@/i18n";
import { router } from "@/router";
import { useToasts } from "./toasts";

/** Set once the server this page is served with was offered, or passed by. */
const PROPOSED = "girens.proposed";

/** Where to go once signed in: kept while the browser is at the provider. */
const RETURN = "girens.return";

export type Stage =
    | { is: "starting" }
    | { is: "failed"; reason: string }
    | { is: "signIn" }
    | { is: "waiting"; login: BrowserLogin; ister?: boolean }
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
    /** Whether the user runs a server that tells what went wrong on it. */
    const diagnostics = ref(false);
    /** Goes up when something changed that pages show, so that they ask again. */
    const version = ref(0);
    /** Whether the last start ended on a server that did not answer. */
    let unreachable = false;
    let waiting = 0;
    /** The server the sign-in page is to offer, when an address asked for one nobody is signed in to. */
    const asked = ref<string>();
    /** After another account was chosen: its start page, not the page of the one before. */
    let toStart = false;
    /** The code of a Jellyfin server that waits to be approved on another device. */
    const jellyfinCode = ref<string>();

    const account = computed(() => accounts.value.find((one) => one.active));
    const connected = computed(() => stage.value.is === "connected");
    const isIster = computed(() => account.value?.kind === "ister");
    /** What the server in use is called in an address. */
    const serverKey = computed(() => {
        const now = account.value;
        if (!now || !server.value) return undefined;
        return now.kind === "ister" ? keyOf(now) : server.value.id.toLowerCase();
    });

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
        diagnostics.value = false;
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
        diagnostics.value = isAdmin && (await core.hasDiagnostics().catch(() => false));
        version.value++;
        stage.value = { is: "connected" };
        asked.value = undefined;
        await toAddress();
    }

    /** Makes the address name the server in use, on the page that was asked for. */
    async function toAddress(): Promise<void> {
        const key = serverKey.value;
        if (!key) return;
        await router.isReady();
        const back = sessionStorage.getItem(RETURN);
        sessionStorage.removeItem(RETURN);
        const start = toStart;
        toStart = false;
        if (start) return void (await router.replace({ name: "home", params: { server: key } }));
        // Back from signing in: the page that was asked for before it.
        if (back?.startsWith("#/")) await router.replace(back.slice(1));
        const now = router.currentRoute.value;
        const named = String(now.params.server ?? "").toLowerCase();
        if (named === key) return;
        // The page stays when the address only did not say which server
        // yet; one of another server means nothing here.
        if ((!named || named === LAST) && now.name) {
            await router.replace({ name: now.name, params: { ...now.params, server: key }, query: now.query });
        }
        else await router.replace({ name: "home", params: { server: key } });
    }

    /**
     * Makes the account in use one that uses the server `wanted`, as an
     * address names it. `false`: nobody is signed in to that server.
     */
    async function useServer(wanted: string): Promise<boolean> {
        await loadAccounts();
        const fits = (one: Account) => keyOf(one)?.toLowerCase() === wanted;
        const now = accounts.value.find((one) => one.active);
        if (now && fits(now)) return true;
        const other = accounts.value.find(fits);
        if (other) {
            await bridge().switchAccount(other.id);
            await loadAccounts();
            return true;
        }
        // An account of plex.tv may use more servers than the one it used last.
        for (const one of accounts.value.filter((one) => one.kind === "plex")) {
            try {
                await bridge().switchAccount(one.id);
                await bridge().restoreAccount();
                const servers = await bridge().servers();
                if (!servers.some((choice) => choice.id.toLowerCase() === wanted)) continue;
                await bridge().connectServer(servers.find((choice) => choice.id.toLowerCase() === wanted)!.id);
                await loadAccounts();
                return true;
            } catch (error) {
                console.warn(error);
            }
        }
        // Back to who was in use.
        if (now) await bridge().switchAccount(now.id).catch(() => {});
        await loadAccounts();
        return false;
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

    async function start(wanted?: string): Promise<void> {
        unreachable = false;
        try {
            if (wanted && !(await useServer(wanted))) {
                // Nobody is signed in to the server the address names: that
                // is what to sign in to, and the page asked for comes after.
                forget();
                asked.value = wanted;
                sessionStorage.setItem(RETURN, location.hash);
                stage.value = { is: "signIn" };
                return;
            }
            await loadAccounts();
            if (!accounts.value.some((one) => one.active)) {
                stage.value = accounts.value.length ? { is: "servers" } : { is: "signIn" };
                if (accounts.value.length) checkReachable();
                return;
            }
            // `useServer` may have connected already, to another server of the account.
            if (wanted && (await bridge().server().catch(() => undefined))) return await nowConnected();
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
        await start(serverInHash(location.hash));
        follow();
    }

    /** Has the session follow the address, and other tabs. */
    function follow(): void {
        // Another server in the address, by a link, a bookmark or going
        // back: that server it is.
        watch(
            () => String(router.currentRoute.value.params.server ?? "").toLowerCase(),
            async (named) => {
                if (stage.value.is !== "connected" || !named) return;
                const key = serverKey.value;
                if (named === key) return;
                if (named === LAST) return void toAddress();
                const here = location.hash;
                stage.value = { is: "starting" };
                forget();
                await start(named);
                // `start` leaves the page alone; the address still says which.
                if ((stage.value as Stage).is === "connected" && location.hash !== here && serverInHash(here) === serverKey.value) {
                    await router.replace(here.slice(1));
                }
            },
        );
        // An account that was signed out in another tab is gone here too.
        window.addEventListener("storage", (event) => {
            if (event.key !== KEPT + "config") return;
            const was = account.value?.id;
            void loadAccounts().then(() => {
                if (was && !accounts.value.some((one) => one.id === was)) {
                    forget();
                    void toOverview();
                }
            });
        });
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
        toStart = true;
        await guarded(() => bridge().switchAccount(one.id));
        await start();
        // An Ister server that answers but lets nobody in: the sign-in to
        // it ran out, and signing in again is what opens it.
        const ended = (stage.value as Stage).is;
        if (ended === "servers" && !unreachable && one.kind === "ister" && one.serverUrl) {
            await signInIster(one.serverUrl);
        }
        // A Jellyfin server that no longer takes the session: its address
        // is filled in on the page to sign in at.
        if (ended === "servers" && !unreachable && one.kind === "jellyfin" && one.serverUrl) {
            asked.value = one.serverUrl;
            stage.value = { is: "signIn" };
        }
    }

    async function removeAccount(one: Account): Promise<void> {
        if (one.active) forget();
        await guarded(() => bridge().removeAccount(one.id));
        await toOverview();
    }

    async function signInPlex(): Promise<void> {
        passProposal();
        const mine = ++waiting;
        // Opened at the click, or the browser holds it back as a pop-up. A
        // television opens nothing: its code is typed on another device.
        const page = television ? null : window.open("about:blank", "_blank");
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
        passProposal();
        if (television) return signInIsterCode(address);
        busy.value = true;
        await guarded(async () => {
            // The provider sends the browser back to this page.
            const redirect = location.origin + location.pathname;
            const url = await bridge().startIsterPageLogin(address.trim(), redirect);
            location.assign(url);
        });
        busy.value = false;
    }

    /**
     * Signs in to an Ister server on a television, where a page of the
     * provider is no place to type a password with a remote: a code is
     * shown until it was typed on another device.
     */
    async function signInIsterCode(address: string): Promise<void> {
        const mine = ++waiting;
        busy.value = true;
        await guarded(async () => {
            const login = await bridge().startIsterCode(address.trim());
            busy.value = false;
            stage.value = { is: "waiting", login, ister: true };
            // The core waits as long as the provider asks between two tries.
            while (!(await bridge().finishIsterCode())) {
                if (mine !== waiting) return;
            }
            await nowConnected();
        });
        busy.value = false;
        if (mine === waiting && stage.value.is === "waiting") stage.value = { is: "signIn" };
    }

    async function signInJellyfin(address: string, name: string, password: string): Promise<void> {
        passProposal();
        busy.value = true;
        let done = false;
        try {
            await bridge().jellyfinLogin(address.trim(), name.trim(), password);
            done = true;
        } catch (error) {
            console.warn(error);
            const refused = failureKind(error) === "unauthorized";
            toasts.show(refused ? t("The username or password is not right.") : failureText(error));
        }
        busy.value = false;
        if (done) await nowConnected();
    }

    /**
     * Signs in to a Jellyfin server with a code (Quick Connect): the code
     * is shown until it was approved on a device that is signed in.
     */
    async function signInJellyfinCode(address: string): Promise<void> {
        passProposal();
        const mine = ++waiting;
        busy.value = true;
        await guarded(async () => {
            const found = await bridge().findJellyfin(address.trim());
            if (!found.quickConnect) {
                toasts.show(t("This server does not let you sign in with a code"));
                return;
            }
            jellyfinCode.value = await bridge().startJellyfinCode(found.url);
            busy.value = false;
            while (!(await bridge().finishJellyfinCode())) {
                await new Promise((done) => setTimeout(done, 2000));
                if (mine !== waiting) return;
            }
            jellyfinCode.value = undefined;
            await nowConnected();
        });
        busy.value = false;
        if (mine === waiting) jellyfinCode.value = undefined;
    }

    async function cancelJellyfinCode(): Promise<void> {
        waiting++;
        jellyfinCode.value = undefined;
        await guarded(() => bridge().cancelLogin());
    }

    async function connectWithToken(url: string, token: string): Promise<void> {
        passProposal();
        busy.value = true;
        const done = await guarded(() => bridge().connectUrl(url.trim(), token.trim()));
        busy.value = false;
        if (done) await nowConnected();
    }

    async function signInWithPassword(login: string, password: string, code: string): Promise<void> {
        passProposal();
        busy.value = true;
        const done = await guarded(() => bridge().plexPasswordLogin(login.trim(), password, code.trim()));
        busy.value = false;
        if (done) await chooseOrSignIn();
    }

    /**
     * The Ister server this page is served with, to offer as the first way
     * to sign in: once, to someone who is not signed in anywhere yet.
     */
    async function proposal(): Promise<{ name: string; host: string } | undefined> {
        if (accounts.value.length || asked.value || localStorage.getItem(PROPOSED)) return undefined;
        try {
            const answer = await fetch(new URL("/.well-known/ister", location.origin), {
                cache: "no-store",
                signal: AbortSignal.timeout(6000),
            });
            if (!answer.ok) return undefined;
            // Its name, where to sign in and where its API is, a line each;
            // a host that only serves the page answers with the page.
            const [name, signIn, api] = (await answer.text()).split("\n").map((line) => line.trim());
            if (!name || !/^https?:\/\//.test(signIn ?? "") || !/^https?:\/\//.test(api ?? "")) return undefined;
            return { name, host: location.host };
        } catch {
            return undefined;
        }
    }

    /** The offer was taken or passed by: it is not made again. */
    function passProposal(): void {
        localStorage.setItem(PROPOSED, "1");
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
        diagnostics,
        version,
        connected,
        isIster,
        serverKey,
        asked,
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
        signInJellyfin,
        signInJellyfinCode,
        cancelJellyfinCode,
        jellyfinCode,
        connectWithToken,
        signInWithPassword,
        proposal,
        passProposal,
        cancelSignIn,
        otherServer,
        signOut,
        changed,
        reloadSections,
        nowConnected,
    };
});
