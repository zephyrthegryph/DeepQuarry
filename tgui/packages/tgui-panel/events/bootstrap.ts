import { reportBreadcrumb } from 'tgui/errors';

// The caller has subscribed to col/open. Send immediately and keep retrying
// until this navigation receives its own acknowledgement.
export class PanelBootstrap {
  private timer?: ReturnType<typeof setTimeout>;
  private acknowledged = false;
  private started = false;
  private retries = 0;

  constructor(
    private readonly instance: string | undefined,
    private readonly send: (instance: string) => void,
    private readonly delay = 1000,
  ) {}

  ack(instance: string) {
    if (!instance || instance !== this.instance) return;
    this.acknowledged = true;
    clearTimeout(this.timer);
  }

  start() {
    if (!this.instance || this.started || this.acknowledged) return;
    this.started = true;
    this.send(this.instance);
    this.watch();
  }

  private watch() {
    const token = this.instance;
    if (!token || this.acknowledged || this.timer || this.retries >= 4) return;
    this.timer = setTimeout(
      () => {
        this.timer = undefined;
        this.retries++;
        this.send(token);
        this.watch();
      },
      this.delay * 2 ** this.retries,
    );
  }
}

export const panelBootstrap = new PanelBootstrap(
  (Byond as typeof Byond & { panelInstance?: string }).panelInstance,
  (instance) => {
    reportBreadcrumb('ready-sent', 'panel subscribed');
    Byond.sendMessage('ready', { instance });
  },
);
