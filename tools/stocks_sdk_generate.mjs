#!/usr/bin/env node
/**
 * Regenerate the sdkwork-stocks open-api SDK family.
 *
 * The OpenAPI authority is authored in `tools/stocks_openapi_export.mjs`; this
 * wrapper materializes it and then runs the canonical SDK generator against the
 * `sdks/sdkwork-stocks-open-sdk` workspace.
 *
 * Usage:
 *   node tools/stocks_sdk_generate.mjs
 *   node tools/stocks_sdk_generate.mjs --check
 */

import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const GENERATOR = path.resolve(ROOT, "..", "sdkwork-sdk-generator", "bin", "sdkgen.js");
const OPEN_SDK_ROOT = path.join(ROOT, "sdks", "sdkwork-stocks-open-sdk");
const OPEN_SDK_OUTPUT = path.join(OPEN_SDK_ROOT, "sdkwork-stocks-open-sdk-typescript", "generated", "server-openapi");
const APP_SDK_ROOT = path.join(ROOT, "sdks", "sdkwork-stocks-app-sdk");
const OPEN_SPEC = path.join(ROOT, "apis", "open-api", "stocks", "openapi.json");
const APP_SPEC = path.join(ROOT, "apis", "app-api", "stocks", "openapi.json");

function run(command, args) {
  const result = spawnSync(command, args, { cwd: ROOT, stdio: "inherit" });
  if (result.status !== 0) {
    process.exit(result.status ?? 1);
  }
}

run("node", [path.join(ROOT, "tools", "stocks_openapi_export.mjs")]);
run("node", [path.join(ROOT, "tools", "stocks_app_openapi_export.mjs")]);
if (process.argv.includes("--check")) {
  run("node", [path.join(ROOT, "tools", "stocks_openapi_export.mjs"), "--check"]);
  run("node", [path.join(ROOT, "tools", "stocks_app_openapi_export.mjs"), "--check"]);
  process.stdout.write("[stocks_sdk_generate] check passed\n");
  process.exit(0);
}
run("node", [
  GENERATOR,
  "generate",
  "-i",
  OPEN_SPEC,
  "-o",
  OPEN_SDK_OUTPUT,
  "-n",
  "sdkwork-stocks-open-sdk",
  "-t",
  "custom",
  "-l",
  "typescript",
  "--standard-profile",
  "sdkwork-v3",
  "--sdk-version",
  "0.1.0",
  "--package-name",
  "@sdkwork/stocks-open-sdk",
  "--api-prefix",
  "/open/v3/api/stocks",
  "--base-url",
  "http://127.0.0.1:18083",
  "--description",
  "SDKWork stocks public market-data SDK",
  "--license",
  "AGPL-3.0-or-later",
  "--sdk-root",
  OPEN_SDK_ROOT,
  "--sdk-name",
  "sdkwork-stocks-open-sdk",
]);
run("node", [
  GENERATOR,
  "generate",
  "-i",
  APP_SPEC,
  "-o",
  APP_SDK_ROOT,
  "-n",
  "sdkwork-stocks-app-sdk",
  "-t",
  "app",
  "-l",
  "typescript",
  "--standard-profile",
  "sdkwork-v3",
  "--fixed-sdk-version",
  "0.1.0",
  "--package-name",
  "@sdkwork/stocks-app-sdk",
  "--api-prefix",
  "/app/v3/api",
  "--base-url",
  "http://127.0.0.1:18083",
  "--description",
  "SDKWork stocks authenticated app SDK",
  "--license",
  "AGPL-3.0-or-later",
]);
process.stdout.write("[stocks_sdk_generate] generation completed\n");
