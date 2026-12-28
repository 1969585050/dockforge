import { describe, expect, it } from "vitest";
import type { ContainerInfo, StackSummary } from "../types/dockforge";
import { composeFileFor, composeLocations } from "../utils/compose";

const stack: StackSummary = {
  name: "demo", path: "C:\\library\\demo", workingDir: "E:\\original",
  kind: "compose", composeFiles: ["compose.yaml"], dockerfiles: [],
  fileCount: 1, hasEnv: false, hasEnvExample: false,
};
const container: ContainerInfo = {
  id: "1", shortId: "1", name: "api", image: "web:latest", state: "running",
  status: "Up", created: 0, composeProject: "demo", composeService: "api",
  composeConfigFiles: ["C:\\library\\demo\\compose.yaml"], composeWorkingDir: "E:\\original",
  ports: [{ privatePort: 80, publicPort: 8090, protocol: "tcp" }],
};

describe("定位 Compose", () => {
  it("按项目合并 Docker 容器，区分项目库副本和本机运行目录", () => {
    const rows = composeLocations([stack], [container, { ...container, name: "worker", id: "2" }]);
    expect(rows).toHaveLength(1);
    expect(rows[0]).toMatchObject({ path: "C:\\library\\demo\\compose.yaml", workingDir: "E:\\original", total: 2 });
    for (const word of ["worker", "8090", "e:/original", "c:/library/demo"]) expect(rows[0].search).toContain(word);
  });

  it("可通过已停止的容器定位库外配置，Docker 离线时仍可查找库内项目", () => {
    expect(composeLocations([], [{ ...container, state: "exited" }])[0]).toMatchObject({
      path: container.composeConfigFiles![0], running: 0, managedFile: undefined,
    });
    expect(composeLocations([stack], [])[0].managedFile).toBe("compose.yaml");
  });

  it("使用当前所选的配置，多份配置时不会默选第一个文件", () => {
    const group = { ...stack, composeFiles: ["compose.yaml", "docker-compose.yml"] };
    expect(composeFileFor(group, "docker-compose.yml")).toBe("docker-compose.yml");
    expect(composeFileFor(group, ".env")).toBeUndefined();
    expect(composeFileFor(stack, ".env")).toBe("compose.yaml");
    expect(composeFileFor(group, "api/compose.yml")).toBe("api/compose.yml");
  });
});
