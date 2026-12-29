import { createRouter, createWebHashHistory } from "vue-router";
import type { RouteLocationNormalized } from "vue-router";
import { LAST } from "./core/server-key";

// Every page is one of a server, which its address names first
// (`#/s/<server>/item/12`): a link leads to the same thing in another tab
// or on another device, and two tabs can show two servers. A link by name
// to another page keeps the server of the page it is on.
//
// After the `#`, so that the page can be served from any folder and the
// address before it stays free for what a sign-in comes back with.
/** What a page is told of its address: all but the server, which is the session's. */
function own(route: RouteLocationNormalized): Record<string, unknown> {
    const { server: _server, ...rest } = route.params;
    return rest;
}

export const router = createRouter({
    history: createWebHashHistory(),
    routes: [
        { path: "/s/:server", name: "home", component: () => import("./views/HomeView.vue") },
        {
            path: "/s/:server/library/:id",
            name: "library",
            component: () => import("./views/LibraryView.vue"),
            props: own,
        },
        {
            path: "/s/:server/item/:id",
            name: "item",
            component: () => import("./views/ItemView.vue"),
            props: own,
        },
        {
            path: "/s/:server/person/:id",
            name: "person",
            // Someone of a cast has the page of an artist now; a link that was kept still leads there.
            redirect: (to) => ({ name: "item", params: { server: to.params.server, id: to.params.id }, query: to.query }),
        },
        { path: "/s/:server/read/:id", name: "read", component: () => import("./views/ReaderView.vue"), props: own },
        {
            path: "/s/:server/comics/:library",
            name: "comics",
            component: () => import("./views/ComicsView.vue"),
            props: own,
        },
        {
            path: "/s/:server/comics/:library/:series",
            name: "comic-series",
            component: () => import("./views/ComicsView.vue"),
            props: own,
        },
        { path: "/s/:server/photos", name: "photos", component: () => import("./views/PhotosView.vue") },
        { path: "/s/:server/devices", name: "devices", component: () => import("./views/DevicesView.vue") },
        { path: "/s/:server/server", name: "server", component: () => import("./views/AdminView.vue") },
        { path: "/s/:server/diagnostics", name: "diagnostics", component: () => import("./views/DiagnosticsView.vue") },
        { path: "/s/:server/plays", name: "plays", component: () => import("./views/PlaysView.vue") },
        { path: "/s/:server/upload", name: "upload", component: () => import("./views/UploadView.vue") },
        { path: "/s/:server/search", name: "search", component: () => import("./views/SearchView.vue") },
        { path: "/s/:server/playlists", name: "playlists", component: () => import("./views/PlaylistsView.vue") },
        { path: "/s/:server/settings", name: "settings", component: () => import("./views/SettingsView.vue") },
        {
            // An address from before the server was in it leads to the
            // server used last; one that names a server but no page of it,
            // to the start of that server.
            path: "/:rest(.*)*",
            redirect: (to) => {
                const named = /^\/s\/([^/]+)/.exec(to.path);
                if (named) return { path: `/s/${named[1]}` };
                return { path: `/s/${LAST}${to.path === "/" ? "" : to.path}`, query: to.query };
            },
        },
    ],
    scrollBehavior(_to, _from, saved) {
        return saved ?? { top: 0 };
    },
});
