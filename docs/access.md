# Cloudflare Access

Two Access applications, so that a session for one does not open the other:

| Application | Protects | Policy | Setting in the app |
|---|---|---|---|
| Web | the web host | only the owner | `APP_ACCESS_TEAM_DOMAIN`, `APP_ACCESS_AUD` |
| Agents | a separate host for `/mcp`, with Managed OAuth and dynamic client registration limited to the callback URLs of the client | only the owner | `APP_ACCESS_MCP_AUD` |

Managed OAuth gives the client an opaque token. Cloudflare resolves it and sends the signed identity in `Cf-Access-Jwt-Assertion`, which the app verifies. A separate host is the pattern already in use elsewhere; Managed OAuth on a path of the web host has not been tested.

`/ingest` needs a public path override, because the Shortcut cannot sign in. The iPhone key protects it.

An agent on the same private Docker network can call `/mcp` directly with its own key.
