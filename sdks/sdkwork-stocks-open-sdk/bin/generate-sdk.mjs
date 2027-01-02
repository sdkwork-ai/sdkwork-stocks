#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const familyRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const workspaceRoot = path.resolve(familyRoot, "..", "..", "..");
const generator = path.join(workspaceRoot, "sdkwork-sdk-generator", "bin", "sdkgen.js");
const input = path.join(familyRoot, "openapi", "sdkwork-stocks-open-api.sdkgen.json");
const output = path.join(familyRoot, "sdkwork-stocks-open-sdk-typescript", "generated", "server-openapi");

const result = spawnSync(process.execPath, [
  generator, "generate",
  "-i", input,
  "-o", output,
  "-n", "sdkwork-stocks-open-sdk",
  "-t", "custom",
  "-l", "typescript",
  "--sdk-version", process.env.SDK_VERSION || "0.1.0",
  "--base-url", "http://127.0.0.1:18083",
  "--api-prefix", "/open/v3/api/stocks",
  "--package-name", "@sdkwork/stocks-open-sdk",
  "--standard-profile", "sdkwork-v3",
  "--description", "SDKWork Stocks Open API SDK",
  "--license", "AGPL-3.0-or-later",
  "--sdk-root", familyRoot,
  "--sdk-name", "sdkwork-stocks-open-sdk",
], { cwd: workspaceRoot, stdio: "inherit" });
if (result.error) throw result.error;
process.exit(result.status ?? 1);
