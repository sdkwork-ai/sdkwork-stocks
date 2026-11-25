#!/usr/bin/env node
/**
 * Refresh stocks quote snapshots/daily bars on a fixed interval.
 *
 * This is the scheduling wrapper around `tools/stock_quote_import.mjs`; it adds
 * abort handling, bounded failure backoff and structured pass logs. It does not
 * change the importer's fetch/validate/apply behavior.
 *
 * Usage:
 *   node tools/stock_quote_refresh_worker.mjs --once
 *   node tools/stock_quote_refresh_worker.mjs --interval-seconds 60
 */

import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { parseWorkerArgs, runWorker, usage } from "./lib/worker_loop.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const IMPORTER = path.join(ROOT, "tools", "stock_quote_import.mjs");

function runQuoteImport(signal) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [IMPORTER, "--fetch", "--apply"], {
      cwd: ROOT,
      stdio: "inherit",
    });
    const onAbort = () => child.kill("SIGTERM");
    signal.addEventListener("abort", onAbort, { once: true });
    const cleanup = () => signal.removeEventListener("abort", onAbort);
    child.on("error", (error) => {
      cleanup();
      reject(error);
    });
    child.on("close", (code, childSignal) => {
      cleanup();
      if (code === 0) {
        resolve();
        return;
      }
      reject(
        new Error(
          childSignal
            ? `stock quote importer terminated by ${childSignal}`
            : `stock quote importer exited with code ${code}`,
        ),
      );
    });
  });
}

async function main() {
  const options = parseWorkerArgs(process.argv.slice(2), {
    intervalSeconds: 60,
    maxBackoffSeconds: 600,
  });
  if (options.help) {
    process.stdout.write(`${usage("tools/stock_quote_refresh_worker.mjs", "Refresh stocks quotes.")}\n`);
    return;
  }
  const controller = new AbortController();
  const stop = () => controller.abort();
  process.once("SIGINT", stop);
  process.once("SIGTERM", stop);
  await runWorker({
    name: "stocks-quote-refresh",
    runOnce: runQuoteImport,
    signal: controller.signal,
    intervalSeconds: options.intervalSeconds,
    maxBackoffSeconds: options.maxBackoffSeconds,
    once: options.once,
  });
}

main().catch((error) => {
  process.stderr.write(`[stock_quote_refresh_worker] ${error.message}\n`);
  process.exitCode = 1;
});
