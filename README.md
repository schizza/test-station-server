# Test Station Server

A standalone lightweight web server for diagnosing requests from weather stations.

Rust-based, all-in-one web server.

## Features

- estimates which protocol the station is using: `WSLink` vs `PWS/WU`
- distinguishes `SSL` and `non-SSL` routes based on proxy headers
- temporarily stores `query string`, `form body`, `relevant headers`, and `raw payload`
- keeps each session for 5 minutes and then destroys it
- stores no cookies and writes no data to disk; all statistics are kept only in temporary memory and discarded after 5 minutes

## Run

```bash
cd tools/test-station-server
cargo run
```

## Docker Compose

```bash
cd tools/test-station-server
docker compose up --build -d
```

The service listens on port `8099` by default.

Optional environment variables:

```bash
TEST_STATION_BIND=0.0.0.0:8099
TEST_STATION_BASE_DOMAIN=test-station.schizza.cz
TEST_STATION_SESSION_TTL_SECS=300
TEST_STATION_MAX_BODY_BYTES=65536
```

## Proxy Behind Traefik

The server does not handle TLS termination by itself. It assumes TLS is handled by Traefik or another reverse proxy, which forwards information about the original route in upstream headers.

The server reads these headers:

- `X-Forwarded-Proto`
- `X-Forwarded-Port`
- `X-Forwarded-Host`
- `X-Forwarded-For`
- `Forwarded`
- optionally `X-Test-Station-Route-Security: ssl|non-ssl`

`X-Forwarded-Proto` is usually enough. If you want to explicitly distinguish two Traefik routes, add a custom middleware that sets `X-Test-Station-Route-Security`.

An example dynamic configuration is available in [examples/traefik-dynamic.yml](examples/traefik-dynamic.yml).

Note for Traefik v3:

- use `HostRegexp(\`[a-z0-9]+\.test-station\.your-domain\.tld\`)` for wildcard subdomains
- the older syntax `HostRegexp(\`{code:[a-z0-9]+}.test-station.your-domain.tld\`)` is tied to v2 syntax and in v3 often results in the router not matching the request at all
- if the base domain opens but the subdomain returns `404 page not found`, the problem is usually the `HostRegexp` match or a missing wildcard DNS record
- write the regular expression with single backslashes (`\.`), a doubled backslash (`\\.`) inside the backticks never matches a hostname

### Stations with legacy TLS ciphers

Some stations, for example the Bresser 7003700, offer only plain RSA key exchange with AES-CBC cipher suites.
Traefik rejects those by default.
The TLS handshake then fails before any request is sent, so the session stays empty and the only trace is a debug line in the Traefik log:

```text
http: TLS handshake error from <ip>: tls: no cipher suite supported by both client and server; client offered: [3d 35 3c 2f ff]
```

The example configuration therefore gives the session subdomains their own TLS options that also accept these suites.
Named TLS options are applied to HTTP routers only for `Host()` rules, never for `HostRegexp()`.
A TCP router does honour them for `HostSNIRegexp()`, so the example terminates TLS for the session subdomains in a TCP router and passes the plain HTTP stream to an extra local entry point.
The weak suites stay limited to the session subdomains, the base domain and every other service on the same Traefik keep the default TLS options.

The extra entry point has to be added to the static configuration:

```yaml
entryPoints:
  test-station-inner:
    address: "127.0.0.1:8443"
    proxyProtocol:
      trustedIPs:
        - "127.0.0.1/32"
```

PROXY protocol between the TCP router and the inner entry point keeps the real IP address of the station in `X-Forwarded-For`.

## Routing Model

- `GET /` on the base domain shows the session generator
- `POST /api/sessions` creates a new session
- results are available only on the base domain via `/results/<code>`
- session JSON is available only on the base domain via `/api/sessions/<code>`
- requests sent to the session subdomain are stored as captured events

## Notes

- sessions are purely in-memory; they disappear after restart and expire after 5 minutes
- after TTL expires, the data is deleted and the subdomain stops being valid
- the `PWS/WU` vs `WSLink` heuristic is intentionally simple and mainly relies on known parameters such as `ID/PASSWORD` or `wsid/wspw`
