import "./core/old";
import { createApp } from "vue";
import { createPinia } from "pinia";
import App from "./App.vue";
import { router } from "./router";
import { loadLanguage } from "./i18n";
import { keepScroll } from "./core/scroll";
import { startSpatial } from "./core/spatial";
import { leaveApplication } from "./core/tv";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/tv.css";

keepScroll(router);

// "Back" where there is nothing to go back to: to the start page, and from
// there out of the application, as a television expects.
startSpatial(router, () => {
    const name = router.currentRoute.value.name;
    if (name && name !== "home") void router.replace({ name: "home" });
    else leaveApplication();
});

// Not awaited at the top of the file: the browsers of older televisions
// cannot.
void loadLanguage().then(() => createApp(App).use(createPinia()).use(router).mount("#app"));
