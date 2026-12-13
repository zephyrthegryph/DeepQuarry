import { loadStyleSheet } from 'common/assets';
import {
  activeEmbedded,
  applyEmbeddedMessage,
  createEmbeddedBackend,
  type EmbeddedBackend,
  setActiveEmbedded,
} from './embedded';
import { handleLoadAssets } from './events/handlers/assets';
import { sendByondMessage } from './events/sendMessage';
import { configAtom } from './events/store';
import { prepareRequestedInterface } from './interfacePreparation';

type Child = {
  wid: string;
  document: string;
  kind?: string;
  interface?: string;
  type?: string;
  payload?: unknown;
};
type View = {
  name: string;
  title: string;
  backend?: EmbeddedBackend;
  token?: string;
  ready?: boolean;
};
type Surface = { views: View[]; active?: View };
type Sender = (type: string, message: Record<string, unknown>) => void;

/** A document owns its views. DM owns subscriptions and validates actions.
 * A pending local view has no authority to send actions until bound. */
export class WindowHost {
  private state: Surface = { views: [] };
  private listeners = new Set<() => void>();
  private cancelled = new Set<string>();

  constructor(private send: Sender = sendByondMessage) {}

  snapshot = () => this.state;
  subscribe = (callback: () => void) => {
    this.listeners.add(callback);
    return () => {
      this.listeners.delete(callback);
    };
  };

  private publish(views: View[], active?: View) {
    this.state = { views, active };
    setActiveEmbedded(active?.backend ?? null);
    for (const callback of this.listeners) callback();
  }

  focus(view?: View) {
    if (!view || this.state.views.includes(view)) {
      this.publish(this.state.views, view);
    }
  }

  request(name: string, title: string, submit: () => void) {
    const previous = this.state.views.find((view) => view.name === name);
    if (previous) {
      this.focus(previous);
      return;
    }
    this.cancelled.delete(name);
    const view = { name, title };
    this.publish([...this.state.views, view], view);
    // Warm the route in parallel with the authoritative request.
    prepareRequestedInterface(name)?.catch(() => undefined);
    submit();
  }

  close(view: View, notify = true) {
    if (!this.state.views.includes(view)) return;
    if (!view.backend) this.cancelled.add(view.name);
    if (notify && view.backend) return view.backend.send('close');
    const views = this.state.views.filter((entry) => entry !== view);
    this.publish(
      views,
      this.state.active === view ? views.at(-1) : this.state.active,
    );
  }

  reset() {
    this.cancelled.clear();
    if (this.state.views.some((entry) => entry.backend === activeEmbedded())) {
      setActiveEmbedded(null);
    }
    this.publish([]);
  }

  open = (message: Child) => {
    const { wid, document: token, interface: name } = message;
    if (!wid || !token || !name || message.kind !== 'lobby') return;
    const current = this.state.views.find((view) => view.backend?.id === wid);
    if (current?.token === token) {
      current.backend?.send('ready');
      return;
    }
    const reply = (type: string, payload = {}) =>
      this.send('wm/child', { wid, document: token, type, payload });
    if (this.cancelled.delete(name)) {
      reply('close');
      return;
    }
    const pending =
      current ??
      this.state.views.find((view) => !view.backend && view.name === name);
    const backend: EmbeddedBackend = createEmbeddedBackend(
      wid,
      (type, payload = {}) => {
        const view = this.state.views.find(
          (entry) => entry.backend === backend,
        );
        if (!view) return;
        reply(type, payload);
        if (type === 'close') this.close(view, false);
      },
    );
    const view = { name, title: pending?.title ?? name, backend, token };
    const views = pending
      ? this.state.views.map((entry) => (entry === pending ? view : entry))
      : [...this.state.views, view];
    this.publish(
      views,
      pending && this.state.active !== pending ? this.state.active : view,
    );
    backend.send('ready');
  };

  private find(message: Child) {
    return this.state.views.find(
      (view) =>
        view.backend &&
        view.backend.id === message.wid &&
        view.token === message.document,
    );
  }

  receive = (message: Child) => {
    const view = this.find(message);
    if (!view?.backend || !message.type) return;
    const { type, payload } = message;
    if (type === 'ping') return view.backend.send('ping/reply');
    if (type === 'asset/mappings')
      return handleLoadAssets(payload as Record<string, string>);
    if (type === 'asset/stylesheet' && typeof payload === 'string')
      return loadStyleSheet(payload);
    applyEmbeddedMessage(view.backend, type, payload, true);
    if (type !== 'update') return;
    const config = view.backend.store.get(configAtom);
    if (config.interface?.name !== view.name) return;
    const title = config.title || view.title;
    if (view.ready && title === view.title) return;
    const updated = { ...view, title, ready: true };
    this.publish(
      this.state.views.map((entry) => (entry === view ? updated : entry)),
      this.state.active === view ? updated : this.state.active,
    );
  };

  revoke = (message: Child) => {
    const view = this.find(message);
    if (view) this.close(view, false);
  };
}

export const lobbyHost = new WindowHost();
