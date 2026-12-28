export type ProjectKind = "compose" | "dockerfile" | "hybrid" | "unknown";

export type ComposeAction =
  | "up"
  | "up_build"
  | "build"
  | "pull"
  | "restart"
  | "stop"
  | "down";

export type ContainerAction = "start" | "stop" | "restart" | "remove";

export interface StackSummary {
  name: string;
  path: string;
  workingDir?: string;
  kind: ProjectKind;
  composeFiles: string[];
  dockerfiles: string[];
  hasEnv: boolean;
  hasEnvExample: boolean;
  fileCount: number;
  updatedAt?: string;
}

export interface StackFileEntry {
  name: string;
  isDirectory: boolean;
  size: number;
  isSensitive: boolean;
}

export interface EntryLocation {
  stackName: string;
  folder: string;
  isDirectory: boolean;
}

export interface StackDetail {
  summary: StackSummary;
  files: StackFileEntry[];
}

export interface CreateStackRequest {
  name: string;
  kind: ProjectKind;
  composeContent?: string;
  dockerfileContent?: string;
  envContent?: string;
}

export interface ImportStackRequest {
  sourceDir: string;
  targetName?: string;
  overwrite: boolean;
}

export interface UploadFilesRequest {
  stackName: string;
  filePaths: string[];
  createIfMissing: boolean;
  overwrite: boolean;
}

export interface DroppedPathsInfo {
  dirs: string[];
  files: string[];
}

export interface UninstallStackOptions {
  stackName: string;
  composeFile?: string;
  removeVolumes: boolean;
  removeLocalImages: boolean;
  deleteTemplateDir: boolean;
}

export interface DockerfileBuildRequest {
  stackName: string;
  dockerfile: string;
  tag: string;
  noCache: boolean;
  buildArgs?: Record<string, string>;
}

export interface DockerfileRunRequest {
  image: string;
  containerName?: string;
  ports: string[];
  envVars: string[];
  detach: boolean;
  removeOnExit: boolean;
}

export interface PortMapping {
  ip?: string;
  privatePort: number;
  publicPort?: number;
  protocol: string;
}

export interface ContainerInfo {
  id: string;
  networkMode?: string;
  shortId: string;
  name: string;
  image: string;
  imageId?: string;
  state: string;
  status: string;
  health?: string;
  composeProject?: string;
  composeService?: string;
  composeWorkingDir?: string;
  composeConfigFiles?: string[];
  mounts?: { kind?: string; source: string; destination: string; writable: boolean | null }[];
  networks?: { id?: string; name: string; addresses: string[] }[];
  ports: PortMapping[];
  created: number;
}

export interface ImageInfo {
  id: string;
  shortId: string;
  repoTags: string[];
  size: number;
  created: number;
  containers: number;
}

export interface VolumeInfo {
  name: string;
  driver: string;
  mountpoint: string;
  createdAt?: string;
  composeProject?: string;
}

export interface NetworkInfo {
  id: string;
  shortId: string;
  name: string;
  driver: string;
  scope: string;
  internal: boolean;
  subnets?: string[];
  gateways?: string[];
  composeProject?: string;
  composeNetwork?: string;
  connectable?: boolean;
}

export interface CreateNetworkRequest {
  name: string;
  subnet?: string;
  gateway?: string;
  internal: boolean;
}

export interface NetworkConnectionRequest {
  disconnect: boolean;
  containerId: string;
  networkId: string;
  networkName: string;
  compose?: { stack: string; service: string; file: string; original: string; content: string };
}

export interface DockerOverview {
  connected: boolean;
  serverVersion?: string;
  apiVersion?: string;
  error?: string;
  containers: ContainerInfo[];
  images: ImageInfo[];
  volumes: VolumeInfo[];
  networks: NetworkInfo[];
}

export interface PruneReport {
  containersDeleted: number;
  imagesDeleted: number;
  volumesDeleted: number;
  networksDeleted: number;
  spaceReclaimed: number;
}

export interface SidebarSectionsState {
  stacks: boolean;
  containers: boolean;
  images: boolean;
  volumes: boolean;
  networks: boolean;
}

export interface UiLayoutConfig {
  version: number;
  sidebarWidth: number;
  servicesWidth?: number;
  consoleHeight: number;
  consoleWidescreen: boolean;
  consoleExpanded: boolean;
  sidebarSections: SidebarSectionsState;
}

export interface AppConfig {
  libraryDir: string;
  autoRefreshSeconds: number;
  layout: UiLayoutConfig;
}

export interface GitChange {
  path: string;
  status: string;
  sensitive: boolean;
  untracking?: boolean;
}

export interface GitOverview {
  operation?: GitOperation | null;
  initialized: boolean;
  branch: string | null;
  head: string | null;
  lastMessage: string | null;
  remotes: GitRemote[];
  defaultRemote: string | null;
  upstream?: string | null;
  branches: string[];
  remoteBranches?: string[];
  tags?: string[];
  ahead: number;
  behind: number;
  hasConflicts: boolean;
  changes: GitChange[];
  ignored: string[];
}

export interface GitRemote {
  name: string;
  url: string;
}

export interface GitRange {
  head: string;
  base?: string;
}

export interface GitPushPreview {
  target: { remote: GitRemote; branch: string; remoteBranch: string; head: string; remoteHead: string | null; upstream: string | null };
  base: string;
  commits: GitCommit[];
  sensitivePaths: string[];
}

export interface GitCommit {
  refs?: string;
  hash: string;
  author: string;
  date: string;
  subject: string;
}

export interface GitLogEntry extends GitCommit {
  parents: string[];
  email: string;
  body: string;
}

export interface GitLogQuery {
  reference: string;
  text: string;
  regex: boolean;
  matchCase: boolean;
  author: string;
  days: number;
  path: string;
}

export interface GitActivity {
  time: string;
  message: string;
  status: "success" | "error" | "pending";
}

export type GitResetMode = "soft" | "mixed" | "hard" | "keep";
export type GitIntegrationMethod = "fastForward" | "merge" | "mergeCommit" | "rebase";
export type GitSource = { kind: "local" | "remote" | "pull"; name: string };
export type GitOperationStep = "continue" | "skip" | "abort";
export type GitResolution = "mine" | "theirs" | "edited";

export interface GitOperation {
  kind: "merge" | "rebase" | "conflict";
  branch: string | null;
  commit: string | null;
  current: number | null;
  total: number | null;
  token: string;
}

export interface GitConflictFile {
  path: string;
  version: string;
  reversed: boolean;
  sensitive: boolean;
  mineDeleted: boolean;
  theirsDeleted: boolean;
  mine: string | null;
  theirs: string | null;
  base: string | null;
  result: string | null;
}
export type GitAddPolicy = "ask" | "auto" | "manual";
export type GitIgnoreMode = "shared" | "local" | "unignore";

export interface GitIgnorePlan {
  path: string;
  mode: GitIgnoreMode;
  file: string;
  source: string | null;
  rules: string[];
  sensitive: boolean;
  version: string;
}

export type GitAction =
  | { kind: "init" }
  | { kind: "integrate"; branch: string; head: string | null; source: GitSource; method: GitIntegrationMethod }
  | { kind: "sequence"; token: string; step: GitOperationStep }
  | { kind: "resolve"; path: string; version: string; choice: GitResolution; content?: string; confirmed?: boolean }
  | { kind: "track"; paths: string[] }
  | { kind: "ignore"; plan: GitIgnorePlan }
  | { kind: "forceAdd"; path: string; ignored: boolean; confirmed: boolean }
  | { kind: "untrack"; path: string }
  | { kind: "rollback"; head: string | null; files: GitChange[] }
  | { kind: "reset"; branch: string; head: string; commit: string; mode: GitResetMode }
  | { kind: "squash"; branch: string; head: string; commits: string[]; message: string }
  | { kind: "fetch"; remote: string; background?: boolean }
  | { kind: "pull"; remote: string }
  | { kind: "push"; target: GitPushPreview["target"]; tags: "none" | "all" | "follow"; confirmed?: boolean }
  | { kind: "remote"; name: string; url: string; previous?: string }
  | { kind: "removeRemote"; name: string }
  | { kind: "checkout"; revision: string }
  | { kind: "worktree"; branch: string; head: string; directory: string }
  | { kind: "switch"; branch: string; create: boolean; tracking?: string; start?: string }
  | { kind: "commit"; files: (GitChange & { confirmed?: boolean })[]; message: string; amend?: string };

export interface TaskLogEvent {
  taskId: string;
  title: string;
  stream: "stdout" | "stderr" | "system";
  line: string;
  timestamp: string;
}

export interface TaskFinishedEvent {
  taskId: string;
  title: string;
  success: boolean;
  exitCode?: number;
  message: string;
}

export interface TaskStartedResponse {
  taskId: string;
  title: string;
  command: string;
}

export interface ProjectLogLine {
  containerId: string;
  containerName: string;
  line: string;
}

export type SelectedItem =
  | { kind: "stack"; name: string }
  | { kind: "container"; id: string }
  | { kind: "image"; id: string }
  | { kind: "volume"; name: string }
  | { kind: "network"; id: string }
  | null;

export const dockerViews = { networks: "网络拓扑", images: "全部镜像" } as const;
export type DockerView = keyof typeof dockerViews;

export type ServiceTab = "logs" | "dashboard" | "inspect" | "console";

export type ServiceSelection =
  | { kind: "compose"; project: string; service?: string }
  | { kind: "container"; id: string }
  | { kind: "image"; id: string }
  | { kind: "volume"; name: string }
  | { kind: "network"; id: string }
  | null;
