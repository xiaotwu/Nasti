import { mount } from "svelte";
import "./theme/tokens.css";
import App from "./app/App.svelte";

mount(App, { target: document.getElementById("app")! });
