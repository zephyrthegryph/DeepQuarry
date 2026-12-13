import { useEffect, useSyncExternalStore } from 'react';
import { EmbeddedInterface } from 'tgui/routes';
import { lobbyHost } from 'tgui/windowHost';

/** Keep all open routes mounted. Switching and closing never await the VM. */
export function LobbyViews() {
  const { active, views } = useSyncExternalStore(
    lobbyHost.subscribe,
    lobbyHost.snapshot,
  );
  useEffect(() => () => lobbyHost.reset(), []);
  if (!views.length) return null;
  return (
    <div className="LobbyViews" data-open={!!active}>
      <nav aria-label="Lobby windows">
        <button
          type="button"
          aria-pressed={!active}
          onClick={() => lobbyHost.focus()}
        >
          Lobby
        </button>
        {views.map((view) => (
          <button
            type="button"
            key={view.token ?? view.name}
            aria-pressed={active === view}
            onClick={() => lobbyHost.focus(view)}
          >
            {view.title}
          </button>
        ))}
        {active && (
          <button
            type="button"
            className="LobbyViews__close"
            onClick={() => lobbyHost.close(active)}
            aria-label={`Close ${active.title}`}
          >
            Close ×
          </button>
        )}
      </nav>
      {views.map((view) => (
        <section
          key={view.token ?? view.name}
          hidden={active !== view}
          aria-label={view.title}
          aria-busy={!view.ready}
        >
          {view.ready && view.backend ? (
            <EmbeddedInterface backend={view.backend} />
          ) : (
            <div role="status">
              Requesting {view.title}…
              <button type="button" onClick={() => lobbyHost.close(view)}>
                Cancel
              </button>
            </div>
          )}
        </section>
      ))}
    </div>
  );
}
