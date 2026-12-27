// Stands in for Windows and for Spotify, so the real interface can run in a plain browser.
(() => {
  const handlers = {}, calls = window.__calls = [];
  const opt = window.__opt || {};
  window.__emit = (n, payload) => (handlers[n] || []).forEach(f => f({ payload }));
  const replies = {
    gaming_state: () => null, pending_action: () => opt.pending || null,
    secret_get: () => opt.signedOut ? null : 'refresh-1', login: () => 'the-code',
  };
  window.__TAURI__ = {
    core: { invoke: async (c, a) => { calls.push([c, a]); if (opt.fail?.[c]) throw opt.fail[c]; return replies[c]?.(a) ?? null; } },
    app: { getVersion: async () => '0.0.0-test' },
    event: { listen: async (n, f) => { (handlers[n] ||= []).push(f); return () => {}; } },
    window: { getCurrentWindow: () => ({ minimize: () => calls.push(['min']), toggleMaximize: () => calls.push(['max']), close: () => calls.push(['close']), isMaximized: async () => false }) },
  };
})();
