import { computed, shallowRef } from "vue";

export interface UpdateOffer { version: string; notes: string }
export interface UpdateBackend {
  check(): Promise<{ current: string; update: UpdateOffer | null }>;
  download(version: string, report: (percent: number) => void): Promise<void>;
  install(version: string): Promise<void>;
}

export function useAppUpdate(backend: UpdateBackend, assertIdle: () => void, save: () => Promise<unknown>) {
  const visible = shallowRef(false);
  const phase = shallowRef<"idle" | "checking" | "available" | "current" | "downloading" | "installing">("idle");
  const current = shallowRef("");
  const offer = shallowRef<UpdateOffer>();
  const progress = shallowRef(0);
  const error = shallowRef("");
  const busy = computed(() => phase.value === "downloading" || phase.value === "installing");

  async function check(automatic = false) {
    if (!automatic) visible.value = true;
    if (busy.value || phase.value === "checking") return;
    if (offer.value) { visible.value = true; return; }
    phase.value = "checking";
    error.value = "";
    try {
      const result = await backend.check();
      current.value = result.current;
      offer.value = result.update ?? undefined;
      phase.value = offer.value ? "available" : "current";
      if (automatic && offer.value) visible.value = true;
    } catch (err) {
      error.value = String(err);
      phase.value = "idle";
    }
  }

  async function install() {
    if (!offer.value || busy.value) return;
    const { version } = offer.value;
    error.value = "";
    progress.value = 0;
    try {
      assertIdle();
      phase.value = "downloading";
      await backend.download(version, value => { progress.value = value; });
      assertIdle();
      await save();
      assertIdle();
      phase.value = "installing";
      await backend.install(version);
    } catch (err) {
      phase.value = "available";
      error.value = String(err);
    }
  }

  function close() {
    if (!busy.value) visible.value = false;
  }
  return { visible, phase, current, offer, progress, error, busy, check, install, close };
}
