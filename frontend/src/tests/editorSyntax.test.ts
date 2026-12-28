import { describe, expect, it } from "vitest";
import { languageLabelForFile } from "../utils/cmSetup";
import {
  extractGutterActions,
  findServiceAtLine,
  highlightCodeToHtml,
} from "../utils/editorSyntax";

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
    const actions = extractGutterActions("compose.yaml", RUSTFS_COMPOSE);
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
    const actions = extractGutterActions("Dockerfile", df);
    expect(actions.get(2)).toEqual({ kind: "dockerfile_build" });
    expect(actions.get(3)).toBeUndefined();
  });

  it("escapes html and highlights yaml keys and vars", () => {
    const html = highlightCodeToHtml(
      "compose.yaml",
      'image: "rustfs/rustfs:<tag>"\nport: ${PORT:-9000}\n',
    );
    expect(html).toContain("&lt;tag&gt;");
    expect(html).not.toContain("<tag>");
    expect(html).toContain("tok-key");
    expect(html).toContain("tok-var");
  });

  it("maps file names to language labels", () => {
    expect(languageLabelForFile("compose.yaml")).toBe("YAML");
    expect(languageLabelForFile("Dockerfile")).toBe("Dockerfile");
    expect(languageLabelForFile(".env")).toBe("ENV");
    expect(languageLabelForFile("README.md")).toBe("Markdown");
  });

  it("finds compose service at any line inside its block", () => {
    expect(findServiceAtLine("compose.yaml", RUSTFS_COMPOSE, 1)).toBeNull();
    expect(findServiceAtLine("compose.yaml", RUSTFS_COMPOSE, 2)).toBe("volume-permission-helper");
    expect(findServiceAtLine("compose.yaml", RUSTFS_COMPOSE, 6)).toBe("volume-permission-helper");
    expect(findServiceAtLine("compose.yaml", RUSTFS_COMPOSE, 9)).toBe("rustfs");
    expect(findServiceAtLine("compose.yaml", RUSTFS_COMPOSE, 12)).toBe("rustfs");
    expect(findServiceAtLine("compose.yaml", RUSTFS_COMPOSE, 16)).toBeNull();
    expect(findServiceAtLine("Dockerfile", "FROM alpine\n", 1)).toBeNull();
  });
});
