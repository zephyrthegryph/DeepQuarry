import { reportBreadcrumb } from 'tgui/errors';

// The body-end script already sent ready. Only that navigation's explicit
// acknowledgement stops the retry, even if storage or telemetry is stalled.
export class PanelBootstrap {
  private timer?: ReturnType<typeof setTimeout>;
  private acknowledged = false;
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

  watch() {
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
    reportBreadcrumb('ready-sent', 'panel retry');
    Byond.sendMessage('ready', { instance });
  },
);
