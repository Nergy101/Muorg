import "./xmas.css";
import "./xmas";
import { createApp } from "vue";
import { createPinia } from "pinia";
import App from "./App.vue";
import { useSettingsStore } from "./stores/settings";
import { useContinueListeningStore } from "./stores/continueListening";
import { getBackendMode, setOnlineApiKey, setUnauthorizedHandler } from "./api/client";
import { initWrappedSync } from "./stores/wrappedLog";
import { isLinux } from "./utils/platform";
import "overlayscrollbars/overlayscrollbars.css";
import "./style.css";

// On Linux desktop the webview denies mic/camera/screen-share (see the Rust
// permission handler in src-tauri/src/lib.rs). Make getUserMedia fail fast
// with NotAllowedError so no web code can prompt or open a device.
if (isLinux() && navigator.mediaDevices) {
  navigator.mediaDevices.getUserMedia = () =>
    Promise.reject(new DOMException("Permission denied by the app", "NotAllowedError"));
}

const pinia = createPinia();
const app = createApp(App);
app.use(pinia);

// A 401 on any API call means the server-side key changed: make one bounded,
// device-owned Continue Listening cleanup attempt, then drop the online key and
// open connection settings. Local mode needs no key and stays inert.
let unauthorizedCleanupInProgress = false;
setUnauthorizedHandler(() => {
  if (getBackendMode() !== "online" || unauthorizedCleanupInProgress) return;
  unauthorizedCleanupInProgress = true;
  const settings = useSettingsStore();
  void useContinueListeningStore().clearOwnState()
    .catch(() => undefined)
    .finally(() => {
      setOnlineApiKey("");
      settings.openSettings("connection");
      unauthorizedCleanupInProgress = false;
    });
});

(async () => {
  const settings = useSettingsStore();
  try {
    await settings.loadFromFile();
  } catch {
    // In mock mode or when Tauri isn't available, use defaults
  }
  settings.initTheme();
  initWrappedSync();
  app.mount("#app");
})();
