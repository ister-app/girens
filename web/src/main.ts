import { createApp } from "vue";
import { createPinia } from "pinia";
import App from "./App.vue";
import { router } from "./router";
import { loadLanguage } from "./i18n";
import "./styles/tokens.css";
import "./styles/base.css";

await loadLanguage();
createApp(App).use(createPinia()).use(router).mount("#app");
