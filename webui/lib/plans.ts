import { api } from "@/lib/api";
import { pushToast, useNexus } from "@/lib/store";
import { resyncState } from "@/lib/sse";

let approvalInFlight = false;

/** Approval moves the workspace to Build before starting the accepted plan. */
export async function approvePendingPlan(): Promise<void> {
  if (approvalInFlight || !useNexus.getState().session?.pendingPlan) return;
  approvalInFlight = true;

  try {
    await api.setMode("code");
    useNexus.getState().patchSession({ mode: "code", modeName: "Coding" });
    await api.plan("execute");
    useNexus.setState((state) => ({
      session: state.session
        ? { ...state.session, pendingPlan: undefined, busy: true, planRunning: true }
        : state.session,
    }));
  } catch (error) {
    pushToast(error instanceof Error ? error.message : String(error));
  } finally {
    approvalInFlight = false;
    void resyncState().catch(() => undefined);
  }
}
