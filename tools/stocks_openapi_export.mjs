#!/usr/bin/env node
/**
 * Materialize the `sdkwork-stocks` open-api contract.
 *
 * The document is authored here (single source) and written to
 * `apis/open-api/stocks/openapi.json`. Generated SDKs consume that file.
 *
 * Usage:
 *   node tools/stocks_openapi_export.mjs
 *   node tools/stocks_openapi_export.mjs --check
 */

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const OUTPUT = path.join(ROOT, "apis", "open-api", "stocks", "openapi.json");
const OWNER = "sdkwork-stocks";
const DOMAIN = "stocks";
const AUTHORITY = "sdkwork-stocks-open-api";

const schemas = {
  SdkWorkPlatformErrorCode: {
    type: "integer",
    format: "int32",
    minimum: 40001,
    maximum: 79999,
  },
  FieldError: {
    type: "object",
    additionalProperties: false,
    required: ["field", "message"],
    properties: {
      field: { type: "string" },
      message: { type: "string" },
      code: { type: "integer", format: "int32" },
    },
  },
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
      totalItems: {
        type: "string",
        format: "int64",
        pattern: "^[0-9]+$",
        "x-sdkwork-int64-string": true,
      },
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
      {
        type: "object",
        required: ["data"],
        properties: { data: { $ref: "#/components/schemas/SdkWorkResourceData" } },
      },
    ],
  },
  SdkWorkListResponse: {
    allOf: [
      { $ref: "#/components/schemas/SdkWorkApiResponse" },
      {
        type: "object",
        required: ["data"],
        properties: { data: { $ref: "#/components/schemas/SdkWorkPageData" } },
      },
    ],
  },
  StockInstrument: {
    type: "object",
    additionalProperties: false,
    required: ["id", "companyId", "listingId", "marketCode", "exchangeCode", "ticker", "name", "securityType", "shareClass", "currencyCode", "lotSize", "isTradable", "status"],
    properties: {
      id: { type: "string" },
      tenantId: { type: "string" },
      companyId: { type: "string" },
      listingId: { type: "string" },
      marketCode: { type: "string" },
      exchangeCode: { type: "string" },
      boardCode: { type: ["string", "null"] },
      ticker: { type: "string" },
      name: {
        type: "string",
        description:
          "Company display name resolved in the request locale (Accept-Language), falling back to the zh-CN projection.",
      },
      isin: { type: ["string", "null"] },
      securityType: { type: "string" },
      shareClass: { type: "string" },
      currencyCode: { type: "string" },
      lotSize: { type: "integer" },
      listedAt: { type: ["string", "null"], format: "date" },
      delistedAt: { type: ["string", "null"], format: "date-time" },
      isTradable: { type: "boolean" },
      status: { type: "string" },
      source: { type: "string" },
    },
  },
  StockQuoteSnapshot: {
    type: "object",
    additionalProperties: false,
    required: ["instrumentId", "lastPriceMinor", "asOf", "source"],
    properties: {
      instrumentId: { type: "string" },
      lastPriceMinor: { type: "string" },
      openMinor: { type: ["string", "null"] },
      highMinor: { type: ["string", "null"] },
      lowMinor: { type: ["string", "null"] },
      prevCloseMinor: { type: ["string", "null"] },
      changeMinor: { type: ["string", "null"] },
      changeBps: { type: ["integer", "null"] },
      amplitudeBps: { type: ["integer", "null"] },
      volume: { type: "string" },
      amountMinor: { type: "string" },
      turnoverBps: { type: ["integer", "null"] },
      totalMarketCapMinor: { type: ["string", "null"] },
      floatMarketCapMinor: { type: ["string", "null"] },
      peTtmBps: { type: ["integer", "null"] },
      pbBps: { type: ["integer", "null"] },
      dividendYieldBps: { type: ["integer", "null"] },
      week52HighMinor: { type: ["string", "null"] },
      week52LowMinor: { type: ["string", "null"] },
      asOf: { type: "string", format: "date-time" },
      source: { type: "string" },
    },
  },
  StockDailyBar: {
    type: "object",
    additionalProperties: false,
    required: ["instrumentId", "tradeDate", "openMinor", "highMinor", "lowMinor", "closeMinor", "source"],
    properties: {
      instrumentId: { type: "string" },
      tradeDate: { type: "string", format: "date" },
      openMinor: { type: "string" },
      highMinor: { type: "string" },
      lowMinor: { type: "string" },
      closeMinor: { type: "string" },
      prevCloseMinor: { type: ["string", "null"] },
      changeMinor: { type: ["string", "null"] },
      changeBps: { type: ["integer", "null"] },
      volume: { type: "string" },
      amountMinor: { type: "string" },
      turnoverBps: { type: ["integer", "null"] },
      vwapMinor: { type: ["string", "null"] },
      isAdjusted: { type: "boolean" },
      source: { type: "string" },
      ingestedAt: { type: "string", format: "date-time" },
    },
  },
};

const paths = {
  "/open/v3/api/stocks/instruments": {
    get: operation("instruments.list", "list", [
      query("market_code"),
      query("q"),
      query("page", { type: "integer", minimum: 1, default: 1 }),
      query("page_size", { type: "integer", minimum: 1, maximum: 200, default: 20 }),
    ]),
  },
  "/open/v3/api/stocks/instruments/{instrumentId}": {
    get: operation("instruments.retrieve", "retrieve", [pathParam("instrumentId")]),
  },
  "/open/v3/api/stocks/quotes/snapshots": {
    get: operation("quotes.snapshots.list", "list", [
      query("instrument_ids", { type: "string", description: "Comma-separated instrument ids, maximum 200." }),
    ]),
  },
  "/open/v3/api/stocks/rankings": {
    get: operation("rankings.list", "list", [
      query("metric", {
        type: "string",
        enum: ["change", "market_cap", "amount"],
        default: "change",
        description:
          "Ranked quantity: session change, total market cap, or traded value.",
      }),
      query("order", {
        type: "string",
        enum: ["asc", "desc"],
        default: "desc",
        description: "`asc` on `metric=change` is the top-losers board.",
      }),
      query("market_code", { type: "string", description: "Restrict the board to one market." }),
      query("page", { type: "integer", minimum: 1, default: 1 }),
      query("page_size", { type: "integer", minimum: 1, maximum: 200, default: 20 }),
    ]),
  },
  "/open/v3/api/stocks/instruments/{instrumentId}/quotes/daily": {
    get: operation("quotes.daily.list", "list", [
      pathParam("instrumentId"),
      query("from", { type: "string", format: "date" }),
      query("to", { type: "string", format: "date" }),
      query("page_size", { type: "integer", minimum: 1, maximum: 200, default: 120 }),
    ]),
  },
};

function operation(operationId, kind, parameters) {
  return {
    tags: ["stocks"],
    summary: `Stocks ${operationId}`,
    operationId,
    parameters,
    responses: {
      200: {
        description: "OK",
        content: {
          "application/json": {
            schema: {
              $ref:
                kind === "list"
                  ? "#/components/schemas/SdkWorkListResponse"
                  : "#/components/schemas/SdkWorkResourceResponse",
            },
          },
        },
      },
      400: problemResponse(),
      404: problemResponse(),
      500: problemResponse(),
    },
    security: [],
    "x-sdkwork-owner": OWNER,
    "x-sdkwork-api-authority": AUTHORITY,
    "x-sdkwork-domain": DOMAIN,
    "x-sdkwork-resource": operationId.split(".")[0],
    "x-sdkwork-public": true,
    "x-sdkwork-auth-mode": "anonymous",
    "x-sdkwork-request-context": "WebRequestContext",
    "x-sdkwork-api-surface": "open-api",
    "x-sdkwork-standard-profile": "sdkwork-v3",
  };
}

function query(name, schema = { type: "string" }) {
  return { name, in: "query", required: false, schema };
}

function pathParam(name) {
  return { name, in: "path", required: true, schema: { type: "string", minLength: 1 } };
}

function problemResponse() {
  return {
    description: "Problem detail",
    content: {
      "application/problem+json": {
        schema: { $ref: "#/components/schemas/ProblemDetail" },
      },
    },
  };
}

const document = {
  openapi: "3.1.2",
  info: {
    title: "SDKWork Stocks Open API",
    version: "0.1.0",
    description:
      "Public market-data reads: instrument master, latest quote snapshots and daily bars. " +
      "Prices are decimal strings in currency minor units; change and turnover are integer basis points.",
  },
  servers: [{ url: "http://127.0.0.1:18083" }],
  tags: [{ name: "stocks", description: "Market data" }],
  paths,
  components: {
    schemas,
    securitySchemes: {
      ApiKey: { type: "apiKey", in: "header", name: "X-API-Key" },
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
    process.stderr.write(`[stocks_openapi_export] stale: ${OUTPUT}\n`);
    process.exit(1);
  }
  process.stdout.write(`[stocks_openapi_export] ok paths=${Object.keys(paths).length}\n`);
} else {
  mkdirSync(path.dirname(OUTPUT), { recursive: true });
  writeFileSync(OUTPUT, text, "utf8");
  process.stdout.write(`[stocks_openapi_export] wrote ${OUTPUT} paths=${Object.keys(paths).length}\n`);
}
