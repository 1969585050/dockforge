import type { ContainerInfo, StackSummary } from "../types/dockforge";
import { isComposeFile } from "./editorSyntax";
import { groupContainersByProject } from "./grouping";

export function composeFileFor(stack: StackSummary, active?: string) {
  if (active && (isComposeFile(active) || stack.composeFiles.includes(active))) return active;
  return stack.composeFiles.length === 1 ? stack.composeFiles[0] : undefined;
}

export interface ComposeLocation {
  name: string;
  path: string;
  workingDir: string;
  managedFile?: string;
  running: number;
  total: number;
  search: string;
}

export function composeLocations(stacks: StackSummary[], containers: ContainerInfo[]) {
  const projects = new Map(groupContainersByProject(containers)
    .filter(group => group.isCompose).map(group => [group.label, group]));
  const managed = new Map(stacks.map(stack => [stack.name, stack]));
  const rows: ComposeLocation[] = [];
  for (const name of new Set([...managed.keys(), ...projects.keys()])) {
    const stack = managed.get(name);
    const group = projects.get(name);
    const items = group?.containers ?? [];
    const configFiles = [...new Set(items.flatMap(c => c.composeConfigFiles ?? []))];
    const dir = items.find(c => c.composeWorkingDir)?.composeWorkingDir;
    const names = items.flatMap(c => [c.name, c.composeService, c.image, ...c.ports.map(p => p.publicPort)]);
    const files = stack?.composeFiles.length ? stack.composeFiles : configFiles;
    for (const file of files) {
      const local = stack?.composeFiles.includes(file);
      const path = local && stack ? stack.path + (stack.path.includes("\\") ? "\\" : "/") + file : file;
      const workingDir = stack?.workingDir || dir || stack?.path || "";
      rows.push({
        name, path, workingDir, managedFile: local ? file : undefined,
        running: group?.runningCount ?? 0, total: items.length,
        search: [name, path, workingDir, ...configFiles, ...names].join(" ").replaceAll("\\", "/").toLowerCase(),
      });
    }
  }
  return rows.sort((a, b) => a.name.localeCompare(b.name) || a.path.localeCompare(b.path));
}
