# Notes topology profiles

Machine contract: `specs/topology.spec.json` (`schemaVersion: 2`, archetype `application-http-gateway`).

Platform standard: `../../sdkwork-specs/APP_RUNTIME_TOPOLOGY_ADOPTION.md`

## Active profiles

| Profile id | Command |
| --- | --- |
| `standalone.development` | `pnpm dev`, `pnpm dev:browser`, `pnpm dev:desktop` |
| `cloud.development` | `pnpm dev:browser:cloud`, `pnpm dev:desktop:cloud` |
| `standalone.production` | self-hosted production build |
| `cloud.production` | cloud production deploy |
| `standalone.demo` | independent standalone demonstration deploy |
| `cloud.demo` | independent cloud demonstration deploy |

Loader: `scripts/lib/stocks-topology.mjs` → `@sdkwork/app-topology`.
