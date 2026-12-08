/**
 * Lightweight, dependency-free application toast event dispatcher.
 * Raises custom 'app-toast' events handled by the root App shell.
 */

export function showToast(message, type = "success", options = {}) {
  window.dispatchEvent(
    new CustomEvent("app-toast", {
      detail: { message, type, action: options.action, duration: options.duration },
    })
  );
}

export const toast = {
  success: (message, options) => showToast(message, "success", options),
  error: (message, options) => showToast(message, "error", options),
  info: (message, options) => showToast(message, "info", options),
  warning: (message, options) => showToast(message, "warning", options),
};
