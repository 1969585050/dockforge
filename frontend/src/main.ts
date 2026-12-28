import { createApp } from "vue";
import App from "./App.vue";
import ServiceWindow from "./components/ServiceWindow.vue";
import "./style.css";

const project = location.hash.match(/^#service\/([\w.-]+)$/)?.[1];
const app = project ? createApp(ServiceWindow, { project }) : createApp(App);
app.mount("#app");
