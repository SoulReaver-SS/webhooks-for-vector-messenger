# webhooks-for-vector-messenger

Incoming webhooks for [Vector Messenger](https://vectorapp.io), like Discord's: an HTTP POST comes in and
gets posted to a Vector Community channel or DM by a bot. Anything that can make an HTTP request
(n8n, curl, cron) can post to Vector without speaking Concord itself. The
[Vector SDK](https://docs.rs/vector_sdk) does the real work: identity, joining, key changes,
reconnects and catch-up. This only puts it behind HTTP.

## API

All endpoints except `/health` need `Authorization: Bearer $WEBHOOK_TOKEN`.

| Method | Path | Body | Returns |
| --- | --- | --- | --- |
| GET | `/health` | | `{"ok":true,"npub":"npub1..."}` |
| GET | `/channels` | | communities the bot is in, with channel ids and names |
| POST | `/send` | `{"channel":"<channel id or npub>","text":"..."}` | `{"ok":true,"id":"<event id>"}` |
| POST | `/join` | `{"link":"<public invite link>"}` | `{"ok":true,"community_id":"...","name":"..."}` |

`channel` takes a Community channel id (from `/channels`) or an npub for a DM.

## Configuration

| Variable | Meaning |
| --- | --- |
| `VECTOR_NSEC` | Required. The bot's own nsec. Give it a dedicated identity, never your personal one. |
| `WEBHOOK_TOKEN` | Required. Shared secret for the API, e.g. `openssl rand -hex 32`. |
| `VECTOR_WHITELIST` | Comma-separated npubs whose direct invites are auto-accepted, including invites sent while the bot was offline. Empty: invites stay parked; use `/join` with a link instead. |
| `VECTOR_DATA_DIR` | SDK database location. Default `./vector-data`; the Docker image sets `/data`. |
| `WEBHOOK_LISTEN` | Listen address. Default `127.0.0.1:8787`; the Docker image sets `0.0.0.0:8787` so other containers can reach it. |

## Run (Docker Compose)

Multi-arch images (`linux/amd64`, `linux/arm64`) are built by GitHub Actions and published to GHCR.
Docker picks the right one for your machine.

```yaml
services:
  vector-webhooks:
    image: ghcr.io/soulreaver-ss/webhooks-for-vector-messenger:latest
    restart: unless-stopped
    env_file: ./vector-webhooks.env
    volumes:
      - vector-webhooks-data:/data
    # No ports: only containers on this Compose network can reach it.

volumes:
  vector-webhooks-data:
```

`vector-webhooks.env`:

```sh
VECTOR_NSEC=nsec1...
WEBHOOK_TOKEN=...
VECTOR_WHITELIST=npub1...
```

From n8n, POST to `http://vector-webhooks:8787/send` with a Header Auth credential
(`Authorization` = `Bearer <token>`).

Do not publish port 8787 to the host or the internet: anyone holding the token can post as the bot.

## Run (binary)

Every release ships ready-to-run binaries on the
[Releases page](https://github.com/SoulReaver-SS/webhooks-for-vector-messenger/releases),
with a `SHA256SUMS` file to verify them:

| Platform | File |
| --- | --- |
| Linux x86_64 (PCs, most servers and VPSes) | `...-x86_64-unknown-linux-gnu.tar.gz` |
| Linux ARM64 (Raspberry Pi 4/5 on 64-bit OS, ARM servers) | `...-aarch64-unknown-linux-gnu.tar.gz` |
| macOS Apple Silicon (M1 and newer) | `...-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `...-x86_64-apple-darwin.tar.gz` |
| Windows x86_64 | `...-x86_64-pc-windows-msvc.zip` |

Linux binaries need glibc 2.36 or newer: Debian 12+, Ubuntu 22.10+, Raspberry Pi OS
bookworm or newer.

```sh
tar xzf webhooks-for-vector-messenger-*.tar.gz
cd webhooks-for-vector-messenger-*/
VECTOR_NSEC=nsec1... WEBHOOK_TOKEN=... ./webhooks-for-vector-messenger
```

Run outside Docker, it listens on `127.0.0.1:8787` and keeps its data in `./vector-data`.

## Security

The nsec is the bot's private key: whoever has it can read everything the bot can and post as it.
Keep the env file `chmod 600`, and keep the data volume private too, since it holds the bot's
community keys.

## License

MIT

---

An independent community project, not affiliated with or endorsed by Vector Privacy.
Vector Privacy and the Vector logo are trademarks of Formless Labs.
