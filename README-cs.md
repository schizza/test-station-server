# Test Station Server

Samostatný light-weight web server pro diagnostiku requestů z Metostanic.

Rust-based, all in one webserver.

## Co umí

- odhadnout jaký protokol stanice používá - `WSLink` vs. `PWS/WU`
- rozlišit `SSL` a `non-SSL` routu podle proxy hlavičky
- dočasně ukládá `query-string`, `form body`, `relevantní hlavičky` a `raw payload`
- drží session 5 minut a pak ji zniční
- neukládá žádné cookies, žádná data nejsou ukládána na disk. Statistky se drží pouze v dočasné paměti a po 5 minutách jsou zahozena.

## Spuštění

```bash
cd tools/test-station-server
cargo run
```

Volitelné proměnné:

```bash
TEST_STATION_BIND=0.0.0.0:8099
TEST_STATION_BASE_DOMAIN=test-station.schizza.cz
TEST_STATION_SESSION_TTL_SECS=300
TEST_STATION_MAX_BODY_BYTES=65536
```

## Proxy za Traefikem

Server neumí TLS terminaci sám. Počítá s tím, že TLS řeší Traefik nebo jiný proxy server a do upstream requestu pošle informaci o původní routě.

Server čte tyto hlavičky

- `X-Forwarded-Proto`
- `X-Forwarded-Port`
- `X-Forwarded-Host`
- `X-Forwarded-For`
- `Forwarded`
- volitelně `X-Test-Station-Route-Security: ssl|non-ssl`

`X-Forwarded-Proto` obvykle stačí. Pokud ale chcete explicitně odlišit dvě Traefik routy, přidejte vlastní middleware, který nastaví `X-Test-Station-Route-Security`.

Příklad dynamické konfigurace je v [examples/traefik-dynamic.yml](examples/traefik-dynamic.yml).

Poznámka k Traefik v3:

- pro wildcard subdomény použijte `HostRegexp(\`[a-z0-9]+\.test-station\.your-domain\.tld\`)`
- starší zápis `HostRegexp(\`{code:[a-z0-9]+}.test-station.your-domain.tld`)` je vázaný na v2 syntax a na v3 často skončí tím, že router request vůbec nechytí
- pokud se base doména otevře, ale subdoména vrací `404 page not found`, bývá problém právě v `HostRegexp` matchi nebo v chybějícím wildcard DNS záznamu
- regulární výraz pište s jedním zpětným lomítkem (`\.`), zdvojené lomítko (`\\.`) uvnitř zpětných apostrofů žádný hostname nechytí

### Stanice se starými TLS šiframi

Některé stanice, například Bresser 7003700, nabízí jen šifry s výměnou klíčů přes RSA a AES-CBC.
Traefik je ve výchozím nastavení odmítá.
TLS handshake pak selže dřív, než stanice pošle request, takže session zůstane prázdná a jedinou stopou je ladicí řádek v logu Traefiku:

```text
http: TLS handshake error from <ip>: tls: no cipher suite supported by both client and server; client offered: [3d 35 3c 2f ff]
```

Příklad konfigurace proto dává session subdoménám vlastní TLS volby, které tyto šifry přijímají.
Pojmenované TLS volby se u HTTP routerů uplatní jen pro pravidla `Host()`, nikdy pro `HostRegexp()`.
TCP router je pro `HostSNIRegexp()` respektuje, takže příklad ukončuje TLS pro session subdomény v TCP routeru a čistý HTTP provoz předává na další lokální entry point.
Slabé šifry tak zůstávají jen na session subdoménách, base doména a všechny ostatní služby na stejném Traefiku si nechávají výchozí TLS volby.

Další entry point je potřeba přidat do statické konfigurace:

```yaml
entryPoints:
  test-station-inner:
    address: "127.0.0.1:8443"
    proxyProtocol:
      trustedIPs:
        - "127.0.0.1/32"
```

PROXY protokol mezi TCP routerem a vnitřním entry pointem zachová skutečnou IP adresu stanice v `X-Forwarded-For`.

## Routing model

- `GET /` na base doméně zobrazí generátor session
- `POST /api/sessions` vytvoří novou session
- výsledky jsou dostupné pouze na base doméně přes `/results/<code>`
- session JSON je dostupné pouze na base doméně přes `/api/sessions/<code>`
- requesty na session subdoméně se ukládají jako zachycené eventy

## Poznámky

- session je čistě in-memory, po restartu zmizí, po 5 minutách je expired
- po vypršení TTL se data smažou a subdoména přestane být platná
- heuristika `PWS/WU` vs `WSLink` je záměrně jednoduchá a opírá se hlavně o známé parametry jako `ID/PASSWORD` nebo `wsid/wspw`
