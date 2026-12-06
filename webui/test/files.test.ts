import { describe, expect, test } from "bun:test";
import {
  filterTree,
  formatFileSize,
  splitMiddleTruncatedPath,
  toWorkspaceRelativePath,
} from "../lib/files";
import type { TreeNodeWire } from "../types/wire";

describe("files helpers", () => {
  test("converts absolute workspace paths to relative display paths", () => {
    expect(
      toWorkspaceRelativePath(
        "/home/user/nexus-rs/webui/components/Header.tsx",
        "/home/user/nexus-rs",
      ),
    ).toBe("webui/components/Header.tsx");
    expect(
      toWorkspaceRelativePath(
        "/home/user/nexus-rs/Cargo.toml",
        "/home/user/nexus-rs/",
      ),
    ).toBe("Cargo.toml");
    expect(
      toWorkspaceRelativePath("/home/user/nexus-rs", "/home/user/nexus-rs"),
    ).toBe(".");
    expect(
      toWorkspaceRelativePath("src/main.rs", "/home/user/nexus-rs"),
    ).toBe("src/main.rs");
  });

  test("splits paths for CSS middle truncation keeping filename distinct", () => {
    expect(splitMiddleTruncatedPath("webui/components/FilePreviewView.tsx")).toEqual({
      dirPrefix: "webui/components/",
      fileName: "FilePreviewView.tsx",
    });
    expect(splitMiddleTruncatedPath("Cargo.toml")).toEqual({
      dirPrefix: "",
      fileName: "Cargo.toml",
    });
  });

  test("formats byte sizes cleanly", () => {
    expect(formatFileSize(0)).toBe("0 B");
    expect(formatFileSize(512)).toBe("512 B");
    expect(formatFileSize(1536)).toBe("1.5 KB");
    expect(formatFileSize(2 * 1024 * 1024)).toBe("2.0 MB");
  });

  test("filters file tree preserving matching ancestor folders", () => {
    const sampleTree: TreeNodeWire = {
      name: "nexus-rs",
      path: "/ws/nexus-rs",
      is_dir: true,
      children: [
        {
          name: "src",
          path: "/ws/nexus-rs/src",
          is_dir: true,
          children: [
            { name: "main.rs", path: "/ws/nexus-rs/src/main.rs", is_dir: false, size: 1200 },
            { name: "lib.rs", path: "/ws/nexus-rs/src/lib.rs", is_dir: false, size: 800 },
          ],
        },
        {
          name: "webui",
          path: "/ws/nexus-rs/webui",
          is_dir: true,
          children: [
            { name: "package.json", path: "/ws/nexus-rs/webui/package.json", is_dir: false, size: 600 },
          ],
        },
        { name: "… and 3 more entries", path: "", is_dir: false },
      ],
    };

    const filtered = filterTree(sampleTree, "main.rs", "/ws/nexus-rs");
    expect(filtered).not.toBeNull();
    expect(filtered?.children).toHaveLength(1);
    expect(filtered?.children?.[0]?.name).toBe("src");
    expect(filtered?.children?.[0]?.children?.map((c) => c.name)).toEqual(["main.rs"]);

    expect(filterTree(sampleTree, "nonexistent", "/ws/nexus-rs")).toBeNull();
  });
});
