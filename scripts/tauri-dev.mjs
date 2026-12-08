import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const port = Number(process.env.KODON_DEV_PORT) || 1420;
const instance = (process.env.KODON_INSTANCE || "").trim();

const args = ["tauri", "dev", "--config", "src-tauri/tauri.conf.dev.json", "--features", "dev"];

let tempConfigPath = null;
if (port !== 1420 || instance) {
  const override = {
    build: {
      devUrl: `http://localhost:${port}`,
    },
  };
  if (instance) {
    override.identifier = `com.prash.kodon.dev.${instance}`;
    override.productName = `Kodon Dev (${instance})`;
  }
  tempConfigPath = path.join(os.tmpdir(), `kodon-tauri-dev-${process.pid}.json`);
  fs.writeFileSync(tempConfigPath, JSON.stringify(override, null, 2), "utf8");
  args.push("--config", tempConfigPath);
}

const env = {
  ...process.env,
  KODON_DEV_PORT: String(port),
};

if (instance) {
  env.CARGO_TARGET_DIR = path.resolve("src-tauri", `target-${instance}`);
}

const result = spawnSync("npx", args, {
  stdio: "inherit",
  shell: process.platform === "win32",
  env,
});

if (tempConfigPath) {
  try {
    fs.unlinkSync(tempConfigPath);
  } catch {
    // Ignore cleanup errors
  }
}

process.exit(result.status ?? 1);
