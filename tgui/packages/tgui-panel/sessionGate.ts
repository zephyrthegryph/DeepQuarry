// The local station accepts a TCP handshake while its world is booting.
// Retrying .reconnect during that wait can queue a second reconnect that
// ejects a player just after their successful login. Probe the launcher's
// existing asset origin once while connected, then only poll when down.
export function sessionGate(
  scripts: Iterable<{ src: string }> = document.scripts,
  request: (url: string, options: RequestInit) => Promise<Response> = fetch,
): (() => Promise<boolean>) | undefined {
  const asset = Array.from(scripts).find(({ src }) =>
    /^http:\/\/127\.0\.0\.1:\d+\/[0-9a-f]{2}\/asset\.[0-9a-f]+\.js$/i.test(src),
  );
  if (!asset) return;
  const url = new URL('/session.json', asset.src).href;
  const status = async () => {
    try {
      const response = await request(url, {
        cache: 'no-store',
        credentials: 'omit',
        signal: AbortSignal.timeout(2500),
      });
      if (!response.ok) return;
      const data = await response.json();
      if (
        typeof data?.revision === 'number' &&
        typeof data.phase === 'number'
      ) {
        if (data.accepting === 0 || data.accepting === 1) {
          // On the loopback test station a prior page can outlive the
          // reconnect and its storage grace period. A fresh session is
          // already online at that point. Never eject it with another
          // automatic command. Manual reconnect remains available.
          return data.accepting === 1 && !(data.players > 0);
        }
      }
    } catch {
      // The previous asset helper exits with the server. Wait for its successor.
    }
  };
  const supported = status().then((ready) => {
    if (ready !== undefined) Byond.crumb?.('reconnect-gate', 'enabled');
    return ready !== undefined;
  });
  return async () => {
    // Ordinary local BYOND servers have no session endpoint.
    if (!(await supported)) return true;
    if (!(await status())) return false;
    // Chat and the hidden media player can both receive roundrestart. Share
    // the login grace period so only one requests a connection on readiness.
    try {
      const key = 'last-reconnect:' + url;
      const now = Date.now();
      const previous = Number(window.localStorage.getItem(key));
      if (previous > 0 && now >= previous && now - previous < 10000)
        return false;
      window.localStorage.setItem(key, String(now));
    } catch {
      // Storage may be disabled. The admission check still protects cold starts.
    }
    return true;
  };
}
