import { spawnSync } from "node:child_process";
import path from "node:path";

const targetDir = path.resolve("src-tauri", "target-agent");
const result = spawnSync(
  "cargo",
  ["test", "--manifest-path", "src-tauri/Cargo.toml"],
  {
    stdio: "inherit",
    env: {
      ...process.env,
      CARGO_TARGET_DIR: targetDir,
    },
  }
);

process.exit(result.status ?? 1);
