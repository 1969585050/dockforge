import { describe, expect, it } from "vitest";
import { parse } from "yaml";
import type { ContainerInfo, NetworkInfo, StackSummary } from "../types/dockforge";
import { composeFilesForConnection, editComposeNetwork } from "../utils/composeNetwork";

const network = (name: string): NetworkInfo => ({
  name, id: "abc", shortId: "abc", driver: "bridge", scope: "local", internal: false,
});
const change = (input: string, name: string, remove = false) =>
  editComposeNetwork(input, "demo", "app", network(name), remove).content;

describe("拓扑与 Compose 同步", () => {
  it("按项目和配置标签定位库内相对路径，不回退到不相关的文件", () => {
    const stack: StackSummary = { name: "demo", path: "C:\\library\\demo", workingDir: "/apps/live", kind: "compose",
      composeFiles: ["compose.yml", "compose.dev.yml"], dockerfiles: [], fileCount: 2, hasEnv: false, hasEnvExample: false };
    const source: ContainerInfo = { id: "1", name: "test", shortId: "1", image: "a", state: "running", created: 0,
      status: "Up", ports: [], composeProject: "demo" };
    const find = (...composeConfigFiles: string[]) => composeFilesForConnection({ ...source, composeConfigFiles }, [stack]);
    expect(find()).toEqual(stack.composeFiles);
    expect(find("c:\\library\\demo\\compose.yml", "/apps/live/prod/file.yaml")).toEqual(["compose.yml", "prod/file.yaml"]);
    expect(find("/run/desktop/mnt/host/c/library/demo/compose.yml", "./compose.dev.yml")).toEqual(stack.composeFiles);
    expect(find("/etc/unknown.yml", "/other/demo/compose.yml", "/apps/live/../compose.yml", "/apps/live/.git/test.yml")).toEqual([]);
    expect(composeFilesForConnection({ ...source, composeProject: "other" }, [stack])).toEqual([]);
  });

  it("加入外部网络时保留隐式 default、BOM、行尾、注释、变量和其他服务，重复加入不改文件", () => {
    const prefix = "\uFEFF# 模板\r\nservices:\r\n  db: {image: postgres}\r\n  app:\r\n    image: demo # 保留\r\n";
    const input = prefix + "    environment:\r\n      VALUE: '${TOKEN:-a#b}'\r\n    command: |\r\n      echo hello\r\n";
    const output = change(input, "team-net");
    expect(output.startsWith(input)).toBe(true);
    expect(output.replaceAll("\r\n", "")).not.toContain("\n");
    const doc = parse(output);
    expect(doc.services.app.networks).toEqual(["default", "team-net"]);
    expect(doc.networks["team-net"]).toEqual({ name: "team-net", external: true });
    expect(change(output, "team-net")).toEqual(output);
    expect(change(input, "demo_default")).toBe(input);
  });

  it.each(["{}", "{networks: []}", "{networks: {}}", "{networks: null}"])("支持行内空网络和空服务 %s", entry => {
    const input = "{services: {app: " + entry + "}}";
    const output = change(input, "on");
    const joined = parse(output).services.app.networks;
    expect(Array.isArray(joined) ? joined : Object.keys(joined)).toEqual(["default", "on"]);
    expect(change(output, "on")).toEqual(output);
  });

  it("保留已有映射的 IP 和别名，复用顶层名称，移除不影响共享网络和其他服务", () => {
    const before = "services:\n  app:\n    networks:\n      internal:\n        ipv4_address: 172.20.0.9\n        aliases: [db]\n";
    const tail = "  worker:\n    networks: [public]\nnetworks:\n  internal:\n  public: {external: true, name: shared}\n";
    const input = before + tail;
    const added = change(input, "shared");
    expect(added).toEqual(before + "      public: {}\n" + tail);
    expect(change(added, "shared", true)).toEqual(input);
    expect(change(added, "demo_internal", true)).toEqual("services:\n  app:\n    networks:\n      public: {}\n" + tail);
  });

  it("处理已有资源命名冲突、自定义 default 和带变量的本项目网络名", () => {
    const original = "services:\n  app: { image: test }\nnetworks:\n  shared: {}\n  default: { name: other }\n";
    const added = parse(change(original, "shared"));
    expect(added.services.app.networks).toEqual(["default", "shared_2"]);
    expect(added.networks.shared_2).toEqual({ name: "shared", external: true });
    expect(change(original, "other")).toBe(original);
    const dynamic = original.replace("name: other", "name: '${NET}'");
    expect(editComposeNetwork(dynamic, "demo", "app", { ...network("live"), composeProject: "demo", composeNetwork: "default" }, false).content).toBe(dynamic);
  });

  it.each(["[one, two, three]", "{one: {}, two: {aliases: [foo]}, three: {}}", "[one, two, three, ]",
    "\n      - one\n      - two # 说明\n      - three", "\n      one:\n      two:\n        aliases: [foo]\n      three:"])(
    "从列表和映射的任意位置移除单个网络 %s", value => {
      const text = "services:\n  app:\n    networks: " + value + "\n    image: test\nnetworks: {one: {}, two: {}, three: {}}";
      const keys = ["one", "two", "three"];
      for (const key of keys) {
        const output = change(text, "demo_" + key, true);
        const app = parse(output).services.app;
        expect(app.image).toBe("test");
        expect(Array.isArray(app.networks) ? app.networks : Object.keys(app.networks)).toEqual(keys.filter(k => k !== key));
        expect(change(output, "demo_" + key, true)).toEqual(output);
      }
    });

  it.each(["image: test", "image: test\n    networks: [default]", "image: test\n    networks:\n      default:\n        aliases: [s]"])(
    "移除最后一个网络后不会再隐式加入 default，支持重新加入 %s", fields => {
      const input = "services:\n  app:\n    " + fields + "\n  db: {image: demo}\n";
      const removed = change(input, "demo_default", true);
      expect(parse(removed).services).toEqual({ app: { image: "test", network_mode: "none" }, db: { image: "demo" } });
      expect(parse(change(removed, "shared")).services.app).toEqual({ image: "test", networks: ["shared"] });
    });

  it("移除临时连接时不改原文件，拒绝冲突、共享锚点和无法确认的服务", () => {
    const text = "services:\n  app:\n    image: test";
    expect(change(text, "unmanaged", true)).toBe(text);
    for (const source of ["invalid: [", "services: {}", text + "\n    network_mode: host", text + "\n    networks: &shared [a]",
      text + "\n    <<: { networks: [default] }", text + "\n---\nother: true", text + "\n    networks: wrong"]) {
      for (const remove of [true, false]) expect(() => change(source, "demo_default", remove)).toThrow();
    }
  });
});
