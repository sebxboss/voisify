const T = window.__TAURI__;
export const invoke = (cmd, args) => T.core.invoke(cmd, args);
export const listen = (name, fn) => T.event.listen(name, e => fn(e.payload));
export const win = T.window.getCurrentWindow();
export const version = T.app.getVersion();      // a promise
export const openLink = url => invoke('open_link', { url });
