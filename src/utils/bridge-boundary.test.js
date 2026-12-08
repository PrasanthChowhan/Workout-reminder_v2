import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import mockData from "./mockData.json";

const ROOT = path.resolve(process.cwd());
const SRC_DIR = path.join(ROOT, "src");
const BRIDGE_FILE = path.join(SRC_DIR, "utils", "tauri.js");
const LIB_RS = path.join(ROOT, "src-tauri", "src", "lib.rs");

function walkSourceFiles(dir) {
  const results = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      results.push(...walkSourceFiles(full));
    } else if (/\.(js|jsx|ts|tsx)$/.test(entry.name) && !/\.test\.(js|jsx|ts|tsx)$/.test(entry.name)) {
      results.push(full);
    }
  }
  return results;
}

describe("Tauri single-entry bridge & contract boundary", () => {
  it("routes all @tauri-apps/* and window.__TAURI__ access exclusively through src/utils/tauri.js", () => {
    const violations = [];
    for (const file of walkSourceFiles(SRC_DIR)) {
      if (path.resolve(file) === path.resolve(BRIDGE_FILE)) continue;
      const content = fs.readFileSync(file, "utf8");
      if (/@tauri-apps\//.test(content) || /__TAURI__/.test(content)) {
        violations.push(path.relative(ROOT, file));
      }
    }
    expect(
      violations,
      `Direct Tauri access bypassed single-entry bridge src/utils/tauri.js in: ${violations.join(", ")}`
    ).toEqual([]);
  });

  it("ensures every invoke() command in src/ is registered in src-tauri/src/lib.rs", () => {
    const libSource = fs.readFileSync(LIB_RS, "utf8");
    const handlerMatch = libSource.match(/tauri::generate_handler!\[([\s\S]*?)\]/);
    expect(handlerMatch, "Could not locate tauri::generate_handler! in src-tauri/src/lib.rs").toBeTruthy();

    const registeredCommands = new Set(
      handlerMatch[1]
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean)
        .map((s) => s.split("::").pop())
    );

    const missingCommands = [];
    for (const file of walkSourceFiles(SRC_DIR)) {
      const content = fs.readFileSync(file, "utf8");
      for (const match of content.matchAll(/\binvoke\(\s*["']([a-zA-Z0-9_]+)["']/g)) {
        const cmd = match[1];
        if (!registeredCommands.has(cmd)) {
          missingCommands.push(`${path.relative(ROOT, file)} -> ${cmd}`);
        }
      }
    }
    expect(
      missingCommands,
      `Frontend invoke() calls missing from src-tauri/src/lib.rs generate_handler!: ${missingCommands.join(", ")}`
    ).toEqual([]);
  });

  it("keeps mockData.json aligned with backend AppConfig and RecallSessionCard schemas", () => {
    expect(mockData.app_config).not.toHaveProperty("active_recall_cards");
    expect(mockData.app_config.settings).toMatchObject({
      micro_break_interval_mins: expect.any(Number),
      active_break_interval_mins: expect.any(Number),
      micro_break_duration_secs: expect.any(Number),
      active_break_duration_secs: expect.any(Number),
      run_at_start: expect.any(Boolean),
      daily_prompt: expect.any(String),
      daily_prompt_enabled: expect.any(Boolean),
      micro_break_enabled: expect.any(Boolean),
      day_start_time: expect.any(Number),
    });

    expect(mockData.session_data.card).toMatchObject({
      concept_id: expect.any(String),
      concept_title: expect.any(String),
      variant_id: expect.any(String),
      tags: expect.any(Array),
      difficulty_level: expect.any(String),
      scenario_prose: expect.any(String),
      hint: expect.any(String),
      target_answer_prose: expect.any(String),
      common_trap: expect.any(String),
      explanation: expect.any(String),
      srs_due_date: expect.any(String),
      srs_state: expect.any(Number),
    });
  });
});
