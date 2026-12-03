import { backend } from "./backend";

export type AccountStatus = "unknown" | "signed-out" | "signed-in";

class Account {
  status = $state<AccountStatus>("unknown");
  /** This build can sign in directly (a publisher OAuth client is built in or configured). */
  canConnect = $state(true);
  busy = $state(false);
  /** The signed-in channel's avatar and name (YouTube), once the host knows them. */
  avatarUrl = $state<string | null>(null);
  channelTitle = $state<string | null>(null);
  error = $state<string | null>(null);

  async refresh(): Promise<void> {
    try {
      const status = await backend().account.status();
      this.status = status.connected ? "signed-in" : "signed-out";
      this.canConnect = status.canConnect;
      this.avatarUrl = status.connected ? status.avatarUrl ?? null : null;
      this.channelTitle = status.connected ? status.channelTitle ?? null : null;
    } catch (error) {
      this.status = "signed-out";
      this.error = String(error);
    }
  }

  async connect(): Promise<void> { await this.run(() => backend().account.connect()); }
  async disconnect(): Promise<void> { await this.run(() => backend().account.disconnect()); }
  async configure(json: string): Promise<void> { await this.run(() => backend().account.configure(json)); }

  private async run(action: () => Promise<void>): Promise<void> {
    this.busy = true;
    this.error = null;
    try {
      await action();
      await this.refresh();
    } catch (error) {
      this.error = String(error);
    } finally {
      this.busy = false;
    }
  }
}

export const account = new Account();
