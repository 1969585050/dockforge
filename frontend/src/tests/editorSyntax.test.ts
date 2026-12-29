import { describe, expect, it } from "vitest";
import { syntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { highlightTree } from "@lezer/highlight";
import { ideaHighlightStyle, languageForFile, languageLabelForFile } from "../utils/cmSetup";
import { parseRunTargets } from "../utils/editorSyntax";

const RUSTFS_COMPOSE = `services:
  volume-permission-helper:
    image: alpine:latest
    user: root
    volumes:
      - rustfs_data:/data
    restart: "no"

  rustfs:
    image: rustfs/rustfs:latest
    container_name: rustfs-server
    ports:
      - "127.0.0.1:\${RUSTFS_S3_PORT:-19000}:9000"

volumes:
  rustfs_data:
  rustfs_logs:
`;

describe("editorSyntax utilities", () => {
  it("extracts compose services gutter actions and ignores top-level volumes", () => {
    const { actions } = parseRunTargets("compose.yaml", RUSTFS_COMPOSE);
    expect(actions.get(1)).toEqual({ kind: "compose_all" });
    expect(actions.get(2)).toEqual({
      kind: "compose_service",
      serviceName: "volume-permission-helper",
    });
    expect(actions.get(9)).toEqual({
      kind: "compose_service",
      serviceName: "rustfs",
    });
    // volumes 下的条目不应被识别为服务
    expect(actions.get(16)).toBeUndefined();
    expect(actions.get(17)).toBeUndefined();
  });

  it("extracts dockerfile build action on first FROM", () => {
    const df = "# demo\nFROM alpine:3.20\nFROM busybox:latest\n";
    const { actions, serviceAtLine } = parseRunTargets("Dockerfile", df);
    expect(actions.get(2)).toEqual({ kind: "dockerfile_build" });
    expect(actions.get(3)).toBeUndefined();
    expect(serviceAtLine(2)).toBeNull();
  });

  it("uses the editor's CodeMirror highlighter without changing literal YAML values", () => {
    const doc = 'image: "rustfs/rustfs:<tag>"\nport: "${PORT:-9000}"';
    const state = EditorState.create({ doc, extensions: [languageForFile("compose.yaml")] });
    const tokens: string[] = [];
    highlightTree(syntaxTree(state), ideaHighlightStyle, (from, to) => tokens.push(doc.slice(from, to)));
    expect(tokens).toEqual(expect.arrayContaining(["image", "port", '"rustfs/rustfs:<tag>"', '"${PORT:-9000}"']));
  });

  it("maps file names to language labels", () => {
    expect(languageLabelForFile("compose.yaml")).toBe("YAML");
    expect(languageLabelForFile("Dockerfile")).toBe("Dockerfile");
    expect(languageLabelForFile(".env")).toBe("ENV");
    expect(languageLabelForFile("README.md")).toBe("Markdown");
  });

  it("finds compose service at any line inside its block", () => {
    const { serviceAtLine } = parseRunTargets("compose.yaml", RUSTFS_COMPOSE);
    expect(serviceAtLine(1)).toBeNull();
    expect(serviceAtLine(2)).toBe("volume-permission-helper");
    expect(serviceAtLine(6)).toBe("volume-permission-helper");
    expect(serviceAtLine(9)).toBe("rustfs");
    expect(serviceAtLine(12)).toBe("rustfs");
    expect(serviceAtLine(16)).toBeNull();
  });

  it("keeps gutter and menu targets aligned on comments, blank lines and new sections", () => {
    const lines = ["services:", "  web:", "    labels:", "      name: demo", "# comment", "", "  worker:", "networks:", "  external:"];
    const { actions, serviceAtLine } = parseRunTargets("deploy/compose.dev.yml", lines.join("\r\n"));
    expect([...actions.keys()]).toEqual([1, 2, 7]);
    expect(lines.map((_, i) => serviceAtLine(i + 1))).toEqual([null, "web", "web", "web", "web", "web", "worker", null, null]);
    expect(parseRunTargets("config.yaml", lines.join("\n")).actions.size).toBe(0);
    expect(parseRunTargets("compose.yml", "services:\n  api:").serviceAtLine(3)).toBeNull();
  });
});
