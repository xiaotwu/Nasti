// Google sign-in failures that the person can fix, recognised from the host's messages (which
// arrive in the interface language), with the fix offered next to them.
import { t } from "../i18n";
import { account } from "./account.svelte";
import { ui, type NoticeAction } from "./ui.svelte";
import { updates } from "./updates.svelte";

export type AuthProblem = "client" | "expired";

const markers: Record<AuthProblem, string[]> = {
  // The app's own Google credentials no longer work: only an update helps.
  client: ["Google 登录凭据已失效", "Google sign-in no longer works"],
  // The saved authorization was revoked or has lapsed: signing in again helps.
  expired: ["Google 授权已过期", "Google authorization has expired"],
};

export function authProblem(message: string): AuthProblem | null {
  for (const problem of Object.keys(markers) as AuthProblem[]) {
    if (markers[problem].some(marker => message.includes(marker))) return problem;
  }
  return null;
}

/** The button for `problem`. `afterReconnect` runs once signed in again (e.g. a sync). */
export function authFix(problem: AuthProblem, afterReconnect?: () => void): NoticeAction {
  if (problem === "client") {
    return {
      label: t("检查更新", "Check for updates"), primary: true,
      run: () => { ui.openSettings("about"); void updates.check(); },
    };
  }
  return {
    label: t("重新连接", "Connect again"), primary: true,
    run: () => void account.connect().then(() => { if (!account.error) afterReconnect?.(); }),
  };
}
