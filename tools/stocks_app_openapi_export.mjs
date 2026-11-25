#!/usr/bin/env node
/**
 * Materialize the `sdkwork-stocks` app-api contract (watchlists).
 *
 * Usage:
 *   node tools/stocks_app_openapi_export.mjs
 *   node tools/stocks_app_openapi_export.mjs --check
 */

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const OUTPUT = path.join(ROOT, "apis", "app-api", "stocks", "openapi.json");
const OWNER = "sdkwork-stocks";
const DOMAIN = "stocks";
const AUTHORITY = "sdkwork-stocks-app-api";

const security = [{ AuthToken: [], AccessToken: [] }];

const schemas = {
  SdkWorkPlatformErrorCode: { type: "integer", format: "int32", minimum: 40001, maximum: 79999 },
  ProblemDetail: {
    type: "object",
    additionalProperties: true,
    required: ["type", "title", "status", "code", "traceId"],
    properties: {
      type: { type: "string" },
      title: { type: "string" },
      status: { type: "integer" },
      detail: { type: "string" },
      instance: { type: "string" },
      code: { $ref: "#/components/schemas/SdkWorkPlatformErrorCode" },
      traceId: { type: "string", format: "uuid" },
    },
  },
  SdkWorkApiResponse: {
    type: "object",
    additionalProperties: false,
    required: ["code", "data", "traceId"],
    properties: {
      code: { type: "integer", format: "int32", enum: [0], default: 0 },
      data: { description: "Operation-specific payload typed per response schema." },
      traceId: { type: "string", format: "uuid" },
    },
  },
  PageInfo: {
    type: "object",
    additionalProperties: false,
    required: ["mode"],
    properties: {
      mode: { type: "string", enum: ["offset", "cursor"] },
      page: { type: "integer", minimum: 1 },
      pageSize: { type: "integer", minimum: 1, maximum: 500 },
      totalItems: { type: "string", format: "int64", pattern: "^[0-9]+$", "x-sdkwork-int64-string": true },
      totalPages: { type: "integer", minimum: 0 },
      hasMore: { type: "boolean" },
      nextCursor: { type: ["string", "null"] },
    },
  },
  SdkWorkResourceData: {
    type: "object",
    additionalProperties: false,
    required: ["item"],
    properties: { item: { type: "object", additionalProperties: true } },
  },
  SdkWorkPageData: {
    type: "object",
    additionalProperties: false,
    required: ["items", "pageInfo"],
    properties: {
      items: { type: "array", items: { type: "object", additionalProperties: true } },
      pageInfo: { $ref: "#/components/schemas/PageInfo" },
    },
  },
  SdkWorkResourceResponse: {
    allOf: [
      { $ref: "#/components/schemas/SdkWorkApiResponse" },
      { type: "object", required: ["data"], properties: { data: { $ref: "#/components/schemas/SdkWorkResourceData" } } },
    ],
  },
  SdkWorkListResponse: {
    allOf: [
      { $ref: "#/components/schemas/SdkWorkApiResponse" },
      { type: "object", required: ["data"], properties: { data: { $ref: "#/components/schemas/SdkWorkPageData" } } },
    ],
  },
  StockWatchlist: {
    type: "object",
    additionalProperties: false,
    required: ["id", "name", "isDefault", "visibility", "itemCount", "createdAt", "updatedAt"],
    properties: {
      id: { type: "string" },
      name: { type: "string" },
      description: { type: ["string", "null"] },
      isDefault: { type: "boolean" },
      visibility: { type: "string", enum: ["private", "shared"] },
      itemCount: { type: "integer", minimum: 0 },
      createdAt: { type: "string", format: "date-time" },
      updatedAt: { type: "string", format: "date-time" },
    },
  },
  StockWatchlistItem: {
    type: "object",
    additionalProperties: false,
    required: ["id", "instrumentId", "ticker", "marketCode", "alertEnabled", "sortOrder", "addedAt"],
    properties: {
      id: { type: "string" },
      instrumentId: { type: "string" },
      ticker: { type: "string" },
      marketCode: { type: "string" },
      note: { type: ["string", "null"] },
      alertEnabled: { type: "boolean" },
      sortOrder: { type: "integer" },
      addedAt: { type: "string", format: "date-time" },
    },
  },
  StockWatchlistCommand: {
    type: "object",
    additionalProperties: false,
    required: ["name"],
    properties: {
      name: { type: "string", minLength: 1, maxLength: 64 },
      description: { type: "string", maxLength: 256 },
    },
  },
  StockWatchlistItemCommand: {
    type: "object",
    additionalProperties: false,
    required: ["instrumentId"],
    properties: {
      instrumentId: { type: "string", minLength: 1 },
      note: { type: "string", maxLength: 256 },
    },
  },
};

function operation(operationId, options) {
  return {
    tags: ["stocks"],
    summary: `Stocks ${operationId}`,
    operationId,
    parameters: options.parameters ?? [],
    ...(options.bodySchema
      ? {
          requestBody: {
            required: true,
            content: { "application/json": { schema: { $ref: `#/components/schemas/${options.bodySchema}` } } },
          },
        }
      : {}),
    responses: options.responses,
    security,
    "x-sdkwork-owner": OWNER,
    "x-sdkwork-api-authority": AUTHORITY,
    "x-sdkwork-domain": DOMAIN,
    "x-sdkwork-resource": operationId.split(".")[0],
    "x-sdkwork-public": false,
    "x-sdkwork-auth-mode": "dual-token",
    "x-sdkwork-request-context": "WebRequestContext",
    "x-sdkwork-api-surface": "app-api",
    "x-sdkwork-standard-profile": "sdkwork-v3",
  };
}

function problemResponses() {
  return {
    400: problemResponse(),
    401: problemResponse(),
    404: problemResponse(),
    409: problemResponse(),
    500: problemResponse(),
  };
}

function problemResponse() {
  return {
    description: "Problem detail",
    content: { "application/problem+json": { schema: { $ref: "#/components/schemas/ProblemDetail" } } },
  };
}

function ok(schemaName) {
  return {
    200: {
      description: "OK",
      content: { "application/json": { schema: { $ref: `#/components/schemas/${schemaName}` } } },
    },
  };
}

function created(schemaName) {
  return {
    201: {
      description: "Created",
      content: { "application/json": { schema: { $ref: `#/components/schemas/${schemaName}` } } },
    },
  };
}

function pathParam(name) {
  return { name, in: "path", required: true, schema: { type: "string", minLength: 1 } };
}

const watchlistId = pathParam("watchlistId");
const instrumentId = pathParam("instrumentId");

const paths = {
  "/app/v3/api/stocks/watchlists": {
    get: operation("watchlists.list", { responses: { ...ok("SdkWorkListResponse"), ...problemResponses() } }),
    post: operation("watchlists.create", {
      bodySchema: "StockWatchlistCommand",
      responses: { ...created("SdkWorkResourceResponse"), ...problemResponses() },
    }),
  },
  "/app/v3/api/stocks/watchlists/{watchlistId}/items": {
    get: operation("watchlists.items.list", {
      parameters: [watchlistId],
      responses: { ...ok("SdkWorkListResponse"), ...problemResponses() },
    }),
    post: operation("watchlists.items.create", {
      parameters: [watchlistId],
      bodySchema: "StockWatchlistItemCommand",
      responses: { ...created("SdkWorkResourceResponse"), ...problemResponses() },
    }),
  },
  "/app/v3/api/stocks/watchlists/{watchlistId}/items/{instrumentId}": {
    delete: operation("watchlists.items.delete", {
      parameters: [watchlistId, instrumentId],
      responses: { 204: { description: "No Content" }, ...problemResponses() },
    }),
  },
};

const document = {
  openapi: "3.1.2",
  info: {
    title: "SDKWork Stocks App API",
    version: "0.1.0",
    description: "Authenticated watchlist reads and mutations for the stocks app.",
  },
  servers: [{ url: "http://127.0.0.1:18083" }],
  tags: [{ name: "stocks", description: "Market data" }],
  paths,
  components: {
    schemas,
    securitySchemes: {
      AuthToken: { type: "http", scheme: "bearer", bearerFormat: "JWT" },
      AccessToken: { type: "apiKey", in: "header", name: "Access-Token" },
    },
  },
  "x-sdkwork-owner": OWNER,
  "x-sdkwork-api-authority": AUTHORITY,
  "x-sdkwork-domain": DOMAIN,
  "x-sdkwork-standard-profile": "sdkwork-v3",
};

const text = `${JSON.stringify(document, null, 2)}\n`;
const check = process.argv.includes("--check");
if (check) {
  const existing = readFileSync(OUTPUT, "utf8");
  if (existing !== text) {
    process.stderr.write(`[stocks_app_openapi_export] stale: ${OUTPUT}\n`);
    process.exit(1);
  }
  process.stdout.write(`[stocks_app_openapi_export] ok paths=${Object.keys(paths).length}\n`);
} else {
  mkdirSync(path.dirname(OUTPUT), { recursive: true });
  writeFileSync(OUTPUT, text, "utf8");
  process.stdout.write(`[stocks_app_openapi_export] wrote ${OUTPUT} paths=${Object.keys(paths).length}\n`);
}
