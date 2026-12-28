import { Channel, invoke } from "@tauri-apps/api/core";
import type { UpdateBackend } from "../composables/useAppUpdate";

export const updateBackend: UpdateBackend = {
  check: () => invoke("check_app_update"),
  download(version, report) {
    const progress = new Channel<number>();
    progress.onmessage = report;
    return invoke("download_app_update", { version, progress });
  },
  install: version => invoke("install_app_update", { version }),
};
