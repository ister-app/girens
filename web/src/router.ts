import { createRouter, createWebHashHistory } from "vue-router";

// After the `#`, so that the page can be served from any folder and the
// address before it stays free for what a sign-in comes back with.
export const router = createRouter({
    history: createWebHashHistory(),
    routes: [
        { path: "/", name: "home", component: () => import("./views/HomeView.vue") },
        {
            path: "/library/:id",
            name: "library",
            component: () => import("./views/LibraryView.vue"),
            props: true,
        },
        {
            path: "/item/:id",
            name: "item",
            component: () => import("./views/ItemView.vue"),
            props: true,
        },
        {
            path: "/person/:id",
            name: "person",
            component: () => import("./views/PersonView.vue"),
            props: true,
        },
        { path: "/read/:id", name: "read", component: () => import("./views/ReaderView.vue"), props: true },
        {
            path: "/comics/:library",
            name: "comics",
            component: () => import("./views/ComicsView.vue"),
            props: true,
        },
        {
            path: "/comics/:library/:series",
            name: "comic-series",
            component: () => import("./views/ComicsView.vue"),
            props: true,
        },
        { path: "/photos", name: "photos", component: () => import("./views/PhotosView.vue") },
        { path: "/devices", name: "devices", component: () => import("./views/DevicesView.vue") },
        { path: "/server", name: "server", component: () => import("./views/AdminView.vue") },
        { path: "/search", name: "search", component: () => import("./views/SearchView.vue") },
        { path: "/playlists", name: "playlists", component: () => import("./views/PlaylistsView.vue") },
        { path: "/settings", name: "settings", component: () => import("./views/SettingsView.vue") },
        { path: "/:rest(.*)*", redirect: "/" },
    ],
    scrollBehavior(_to, _from, saved) {
        return saved ?? { top: 0 };
    },
});
