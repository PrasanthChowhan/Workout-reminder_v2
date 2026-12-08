import mockData from "./mockData.json";

/**
 * @typedef {Object} Settings
 * @property {number} micro_break_interval_mins
 * @property {number} active_break_interval_mins
 * @property {number} micro_break_duration_secs
 * @property {number} active_break_duration_secs
 * @property {boolean} run_at_start
 * @property {string} daily_prompt
 * @property {boolean} daily_prompt_enabled
 * @property {boolean} micro_break_enabled
 * @property {number} day_start_time
 */

/**
 * @typedef {Object} RecallSessionCard
 * @property {string} concept_id
 * @property {string} concept_title
 * @property {string} variant_id
 * @property {string[]} tags
 * @property {string} difficulty_level
 * @property {string} scenario_prose
 * @property {string | null} [scenario_code_snippet]
 * @property {string} hint
 * @property {string} target_answer_prose
 * @property {string | null} [target_answer_code]
 * @property {string} common_trap
 * @property {string} explanation
 * @property {string | null} [source_title]
 * @property {string | null} [source_url]
 * @property {string} srs_due_date
 * @property {number} srs_state
 */

/**
 * @typedef {Object} AppConfig
 * @property {Settings} settings
 * @property {string[]} reflection_prompts
 * @property {Array<Record<string, unknown>>} stretches
 * @property {Array<Record<string, unknown>>} tracks
 * @property {Record<string, unknown>} user_progress
 */

/**
 * @typedef {Object} SessionDataPayload
 * @property {RecallSessionCard | null} card
 * @property {string | null} prompt
 * @property {Record<string, unknown> | null} stretch
 */

/**
 * @typedef {Object} InitialBreakDataPayload
 * @property {AppConfig} config
 * @property {SessionDataPayload} session_data
 */

// Safe check if we are running inside Tauri or a regular browser
export const isTauri = typeof window !== "undefined" && !!window.__TAURI__;

/**
 * Wraps Tauri core invoke API. Falls back to mock responses in standard browsers.
 * @template T
 * @param {string} cmd
 * @param {Record<string, unknown>} [args]
 * @returns {Promise<T>}
 */
export async function invoke(cmd, args) {
  if (isTauri) {
    try {
      return await window.__TAURI__.core.invoke(cmd, args);
    } catch (error) {
      console.error(`Tauri invoke error for command '${cmd}':`, error);
      throw error;
    }
  }

  if (import.meta.env.DEV) {
    console.log(`[Browser Mock IPC] invoke: ${cmd}`, args);
  }

  if (cmd === "get_app_config") {
    return /** @type {T} */ (mockData.app_config);
  }

  if (cmd === "get_session_data") {
    return /** @type {T} */ (mockData.session_data);
  }

  if (cmd === "get_initial_break_data") {
    return /** @type {T} */ ({
      config: mockData.app_config,
      session_data: mockData.session_data,
    });
  }

  if (cmd === "get_timer_state") {
    return /** @type {T} */ ({
      micro_left: mockData.app_config.settings.micro_break_interval_mins * 60,
      active_left: mockData.app_config.settings.active_break_interval_mins * 60,
      timer_paused: false,
      current_break_state: null,
      reminder_state: { type: "Active" },
    });
  }

  if (cmd === "check_daily_question_status") {
    return /** @type {T} */ ({
      enabled: mockData.app_config.settings.daily_prompt_enabled,
      answeredToday: true,
      question: mockData.app_config.settings.daily_prompt,
    });
  }

  return /** @type {T} */ ({});
}

/**
 * Wraps Tauri event listen API. Falls back to no-op in browser.
 * @param {string} eventName
 * @param {(event: { payload: unknown }) => void} callback
 * @returns {Promise<() => void>} Unlisten function promise
 */
export function listen(eventName, callback) {
  if (isTauri) {
    return window.__TAURI__.event.listen(eventName, callback);
  }

  if (import.meta.env.DEV) {
    console.log(`[Browser Mock IPC] listen registered for: ${eventName}`);
  }
  return Promise.resolve(() => {
    if (import.meta.env.DEV) {
      console.log(`[Browser Mock IPC] unlisten for: ${eventName}`);
    }
  });
}

/**
 * Custom listener wrapper that handles async lifecycle cancellation safely.
 * Returns an unlisten function that cleans up the event listener subscription.
 * @param {string} eventName
 * @param {(event: { payload: unknown }) => void} callback
 * @returns {() => void} Unlisten function
 */
export function registerListener(eventName, callback) {
  let active = true;
  let unlistenFn = null;

  const sub = listen(eventName, (event) => {
    if (active) callback(event);
  });

  sub.then((fn) => {
    if (!active) {
      fn();
    } else {
      unlistenFn = fn;
    }
  });

  return () => {
    active = false;
    if (unlistenFn) unlistenFn();
  };
}

/**
 * Safely opens a URL inside browser or via Tauri Opener plugin.
 * @param {string} url
 * @returns {Promise<void>}
 */
export function openUrl(url) {
  if (!url || url === "N/A") return Promise.resolve();

  if (isTauri) {
    return invoke("open_external_url", { url }).catch((err) => {
      console.error("Failed to open URL via Tauri:", err);
      window.open(url, "_blank");
    });
  }

  if (import.meta.env.DEV) {
    console.log(`[Browser Mock IPC] openUrl: ${url}`);
  }
  window.open(url, "_blank");
  return Promise.resolve();
}

/**
 * Retrieves the application version through the single-entry Tauri bridge.
 * @returns {Promise<string>}
 */
export async function getAppVersion() {
  if (!isTauri) return "0.1.0";
  const { getVersion } = await import("@tauri-apps/api/app");
  return getVersion();
}

/**
 * Checks for application updates through the single-entry Tauri bridge.
 * @returns {Promise<Awaited<ReturnType<typeof import("@tauri-apps/plugin-updater").check>> | null>}
 */
export async function checkAppUpdates() {
  if (!isTauri) return null;
  const { check } = await import("@tauri-apps/plugin-updater");
  return check();
}
