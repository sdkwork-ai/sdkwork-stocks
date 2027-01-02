# sdkwork-stocks-open-sdk

SDKWork stocks public market-data SDK

## Installation

```bash
npm install @sdkwork/stocks-open-sdk
# or
yarn add @sdkwork/stocks-open-sdk
# or
pnpm add @sdkwork/stocks-open-sdk
```

## Quick Start

```typescript
import { SdkworkCustomClient } from '@sdkwork/stocks-open-sdk';

const client = new SdkworkCustomClient({
  baseUrl: 'http://127.0.0.1:18083',
  timeout: 30000,
});

client.setApiKey('your-api-key');

// Use the SDK
const params = {
  instrument_ids: 'instrument_ids',
};
const result = await client.stocks.quotes.snapshots.list(params);
```

## Authentication

```text
X-API-Key: <apiKey>
```

Configure API key credentials through the generated client API:

```typescript
client.setApiKey('your-api-key');
```


## Configuration (Non-Auth)

```typescript
import { SdkworkCustomClient } from '@sdkwork/stocks-open-sdk';

const client = new SdkworkCustomClient({
  baseUrl: 'http://127.0.0.1:18083',
  timeout: 30000, // Request timeout in ms
  headers: {      // Custom headers
    'X-Custom-Header': 'value',
  },
});
```

## API Modules

- `client.stocks` - stocks API

## Usage Examples

### stocks

```typescript
// Stocks quotes.snapshots.list
const params = {
  instrument_ids: 'instrument_ids',
};
const result = await client.stocks.quotes.snapshots.list(params);
```

## Error Handling

```typescript
import { SdkworkCustomClient, NetworkError, TimeoutError, AuthenticationError } from '@sdkwork/stocks-open-sdk';

try {
  const params = {
    instrument_ids: 'instrument_ids',
  };
  const result = await client.stocks.quotes.snapshots.list(params);
} catch (error) {
  if (error instanceof AuthenticationError) {
    console.error('Authentication failed:', error.message);
  } else if (error instanceof TimeoutError) {
    console.error('Request timed out:', error.message);
  } else if (error instanceof NetworkError) {
    console.error('Network error:', error.message);
  } else {
    throw error;
  }
}
```

## Publishing

This SDK includes cross-platform publish scripts in `bin/`:
- `bin/publish-core.mjs`
- `bin/publish.sh`
- `bin/publish.ps1`

TypeScript check and publish commands materialize workspace dependency versions in a temporary tarball with pnpm. They reject local-only dependency protocols before npm publication and do not rewrite the source `package.json`.

### Check

```bash
./bin/publish.sh --action check
```

### Publish

```bash
./bin/publish.sh --action publish --channel release
```

```powershell
.\bin\publish.ps1 --action publish --channel test --dry-run
```

> Set `NPM_TOKEN` (and optional `NPM_REGISTRY_URL`) before release publish.

## License

AGPL-3.0-or-later

## Regeneration Contract

- HTTP/OpenAPI generator-owned files are tracked in `.sdkwork/sdkwork-generator-manifest.json`.
- HTTP/OpenAPI generation also writes `.sdkwork/sdkwork-generator-changes.json` so automation can inspect created, updated, deleted, unchanged, scaffolded, and backed-up files plus the classified impact areas, verification plan, and execution decision for the latest generation.
- HTTP/OpenAPI apply mode also writes `.sdkwork/sdkwork-generator-report.json` with the full execution report, including `schemaVersion`, `generator`, stable artifact paths, and the execution handoff commands that match CLI `--json` output.
- CLI JSON output also includes an execution handoff with concrete next commands, including reviewed apply commands for dry-run flows.
- Put HTTP/OpenAPI hand-written wrappers, adapters, and orchestration in `custom/`.
- Files scaffolded under `custom/` are created once and preserved across HTTP/OpenAPI regenerations.
- If an HTTP/OpenAPI generated-owned file was modified locally, its previous content is copied to `.sdkwork/manual-backups/` before overwrite or removal.
- RPC SDK source workspaces use convention-first evidence by default: RPC SDK family naming, language workspace naming, `rpc/*.manifest.json`, proto source references, generated client source, and native package manifests.
- Use `sdkgen inspect --protocol rpc` to verify RPC convention evidence. Request persisted generator evidence only with `--emit-control-plane` for release, CI, audit, or migration workflows; evidence paths are derived by generator convention.

<!-- sdkwork:sdk-docs:start -->
<!-- sdkwork-docs:hash=14ac7ca77cca1e83b9abf92ddffdad7b7c6a1e7993d6230769dae47a849117d8 template=1 -->
## SDK Capability Reference (Generated)

> Generated from `sdk-manifest.json`, `specs/component.spec.json`, and the family OpenAPI contract by `sdkwork-specs/tools/sync-sdk-docs.mjs`. Do not edit this block by hand; run the sync command after regenerating the SDK.

### Contract

| Fact | Value |
| --- | --- |
| Title | SDKWork Stocks Open API SDK |
| SDK family | `sdkwork-stocks-open-sdk` |
| SDK owner | `sdkwork-stocks` |
| API authority | `sdkwork-stocks.open` |
| Surface | `open-api` |
| API prefix | `/open/v3/api/stocks` |
| Protocol | `http-openapi` |
| Auth | anonymous |
| Primary client | `see generated README` |
| License | `AGPL-3.0-or-later` |

### Resource Operations

| Resource | Action | HTTP | Auth | Call path | Summary |
| --- | --- | --- | --- | --- | --- |
| `stocks.instruments` | `list` | `GET /open/v3/api/stocks/instruments` | anonymous | `stocks.instruments.list` | Stocks instruments.list |
| `stocks.instruments` | `retrieve` | `GET /open/v3/api/stocks/instruments/{instrumentId}` | anonymous | `stocks.instruments.retrieve` | Stocks instruments.retrieve |
| `stocks.quotes.snapshots` | `list` | `GET /open/v3/api/stocks/quotes/snapshots` | anonymous | `stocks.quotes.snapshots.list` | Stocks quotes.snapshots.list |
| `stocks.rankings` | `list` | `GET /open/v3/api/stocks/rankings` | anonymous | `stocks.rankings.list` | Stocks rankings.list |
| `stocks.quotes.daily` | `list` | `GET /open/v3/api/stocks/instruments/{instrumentId}/quotes/daily` | anonymous | `stocks.quotes.daily.list` | Stocks quotes.daily.list |

### Language Packages

| Language | Package | Install | Workspace | Status |
| --- | --- | --- | --- | --- |
| TypeScript | `@sdkwork/stocks-open-sdk` | `npm install @sdkwork/stocks-open-sdk` | `sdkwork-stocks-open-sdk-typescript` | materialized |

### Dependency SDKs

No dependency SDKs declared (`sdkDependencies: []`).

### Agent And Machine Entrypoints

- [AGENTS.md](AGENTS.md) — agent integration guide
- [sdk-capabilities.json](sdk-capabilities.json) — machine-readable capability index
- [stocks-open-sdk-integration/SKILL.md](skills/stocks-open-sdk-integration/SKILL.md) — integration skill (declared in [skills/README.md](skills/README.md))
- Generated language READMEs: `sdkwork-stocks-open-sdk-typescript/generated/server-openapi/README.md`

### Regenerate And Verify

Run from the repository root:

```bash
node sdks/sdkwork-stocks-open-sdk/bin/generate-sdk.mjs
node ../sdkwork-specs/tools/sync-sdk-docs.mjs --repo .
node ../sdkwork-specs/tools/check-sdk-docs-standard.mjs --repo .
```

### License

`AGPL-3.0-or-later` — see repository [LICENSE](../../LICENSE).
<!-- sdkwork:sdk-docs:end -->
