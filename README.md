# aldi-mcp

**Model Context Protocol (MCP) Server für die Produkt-API von ALDI SÜD.**
Ein kleiner, schneller Rust-Server, der Produkte, Preise, Kategorien, Filialen und Angebote der ALDI-SÜD-Website für KI-Assistenten über **Streamable HTTP** verfügbar macht.

[![Rust](https://img.shields.io/badge/Rust-1.88%2B-orange?logo=rust)](https://www.rust-lang.org)
[![MCP](https://img.shields.io/badge/MCP-Streamable%20HTTP-blue)](https://modelcontextprotocol.io)
[![Transport](https://img.shields.io/badge/transport-HTTP%2FSSE-informational)](#endpunkte)
[![License](https://img.shields.io/badge/license-MIT-green)](#lizenz)

> **Inoffiziell.** Dieses Projekt steht in keiner Verbindung zur ALDI SÜD Dienstleistungs-SE & Co. oHG. Es nutzt die öffentlichen Endpunkte, die auch die Website verwendet. Bitte beachte die Nutzungsbedingungen von ALDI SÜD.

---

## Inhalt

- [Funktionen](#funktionen)
- [Tools](#tools)
- [Schnellstart](#schnellstart)
- [Konfiguration](#konfiguration)
- [Endpunkte](#endpunkte)
- [Client anbinden](#client-anbinden)
- [Docker](#docker)
- [Architektur](#architektur)
- [Entwicklung](#entwicklung)
- [Lizenz](#lizenz)

---

## Funktionen

| | |
|---|---|
| 🔎 **Suche** | Volltextsuche mit Kategorie-, Angebots- und Themenfiltern, Sortierung und Paging |
| 🧾 **Produktdetails** | Preis, Verpackung, Zutaten, Allergene, Nährwerte, Bilder und Badges |
| 🗂️ **Kategorien** | Vollständiger Kategoriebaum mit Schlüsseln, direkt in der Suche verwendbar |
| 🏪 **Filialen** | Filialen im Umkreis einer Koordinate inkl. Öffnungsstatus |
| 📅 **Wochenangebote** | Angebots-Starttage und Themen, Produkte je Angebotstag |
| ⚡ **Schlank** | Ein einzelnes Release-Binary, keine Laufzeitumgebung nötig |
| 🔒 **Read-only** | Keine Schreibzugriffe, keine Zugangsdaten nötig |

## Tools

Der Server stellt sieben Tools bereit. Alle Preise sind in EUR und gelten für den Service-Point **B384** (Standardwert, konfigurierbar).

| Tool | Zweck | Wichtige Parameter |
|---|---|---|
| `search_products` | Volltextsuche im Sortiment | `q`, `category_key`, `promotion_key`, `theme`, `sort` (`relevance`, `price_asc`, `price_desc`), `limit` (12–60), `offset` |
| `get_product` | Vollständiger Datensatz eines Produkts | `sku` |
| `get_products` | Bis zu 120 Produkte in einem Aufruf | `skus`, `detailed` |
| `list_categories` | Kategoriebaum mit Schlüsseln und URLs | `flat` |
| `find_stores` | Filialen nahe einer Koordinate | `latitude`, `longitude`, `radius_km`, `limit`, `offset` |
| `list_offer_days` | Angebots-Starttage und Themen in einem Zeitraum | `from`, `to` |
| `get_offers` | Produkte eines Angebotstags | `date`, `theme`, `max_products` |

**Hinweis zu Angeboten:** ALDI veröffentlicht Angebote nach Starttag. Verwende `list_offer_days`, bevor du Daten für `get_offers` anfragst. Die Abfrage prüft jeden Tag einzeln und dauert deshalb einige Sekunden.

Eine Beispielabfrage aus einem MCP-Client könnte so aussehen:

```jsonc
// tools/call
{
  "name": "search_products",
  "arguments": { "q": "Bio Eier", "sort": "price_asc", "limit": 12 }
}
```

## Schnellstart

Voraussetzungen: [Rust](https://rustup.rs) 1.88 oder neuer.

```bash
git clone https://git.z-code.ai/basti/aldi-mcp.git
cd aldi-mcp
cargo run --release
```

Der Server startet standardmäßig auf `127.0.0.1:8765`:

```bash
curl http://127.0.0.1:8765/health
# {"endpoint":"/mcp","service":"aldi-mcp","status":"ok","version":"0.1.0"}
```

## Konfiguration

Alle Einstellungen laufen über Umgebungsvariablen. Es gibt keine Konfigurationsdatei.

| Variable | Standard | Beschreibung |
|---|---|---|
| `ALDI_MCP_ADDR` | `127.0.0.1:8765` | Bind-Adresse. Außerhalb von Loopback ist die Host-Prüfung standardmäßig aus, siehe unten. |
| `ALDI_SERVICE_POINT` | `B384` | Service-Point für Preise und Verfügbarkeit |
| `ALDI_API_BASE` | `https://asl.api.aldi-sued.de/commerce` | Basis-URL der Produkt-API |
| `ALDI_ALLOWED_HOSTS` | *(nicht gesetzt)* | Kommagetrennte Liste erlaubter `Host`-Header, z. B. `aldi.example.com`. `*` oder leer schaltet die Prüfung aus. |
| `RUST_LOG` | `aldi_mcp=info,…` | Log-Level im [`tracing`](https://docs.rs/tracing)-Format |

**Sicherheit:** Setze `ALDI_ALLOWED_HOSTS` auf den öffentlichen Hostnamen, wenn der Server aus dem Netz erreichbar ist. So lehnt der Server Anfragen mit fremden `Host`-Headern ab. Der Server hat keine eigene Authentifizierung. Schütze ihn bei Bedarf über einen Reverse Proxy.

## Endpunkte

| Pfad | Methode | Zweck |
|---|---|---|
| `/mcp` | `POST`, `GET`, `DELETE` | MCP-Endpunkt (Streamable HTTP) |
| `/health` | `GET` | Health-Check für Load Balancer und Kubernetes-Probes |

## Client anbinden

Der Server spricht **Streamable HTTP** und unterstützt die Protokoll-Versionen `2024-11-05`, `2025-03-26`, `2025-06-18` und `2025-11-25`.

Beispiel für einen MCP-Client mit URL-Konfiguration:

```json
{
  "mcpServers": {
    "aldi": {
      "type": "http",
      "url": "https://aldi.example.com/mcp"
    }
  }
}
```

Lokal, nach `cargo run`: `http://127.0.0.1:8765/mcp`.

## Docker

Das Repository enthält ein mehrstufiges `Dockerfile`. Die Laufzeitstufe basiert auf `debian:bookworm-slim` und läuft als Nicht-Root-Benutzer.

```bash
docker build -t aldi-mcp .
docker run --rm -p 8765:8765 \
  -e ALDI_MCP_ADDR=0.0.0.0:8765 \
  -e ALDI_ALLOWED_HOSTS=localhost \
  aldi-mcp
```

Die Pipeline in `.forgejo/workflows/docker-publish.yml` baut das Image bei jedem Push auf `main` und veröffentlicht es in der Container-Registry.

## Architektur

```
MCP-Client ──(Streamable HTTP /mcp)──▶ aldi-mcp
                                         │
                                         ├── server.rs   Tool-Definitionen (rmcp, #[tool])
                                         ├── client.rs   HTTP-Client für die ALDI-API
                                         │               (Pacing, Timeouts, Fehlerkontext)
                                         └── types.rs    Typen und Mapping der API-Antworten
```

- **`rmcp`** für das MCP-Protokoll, **`axum`** als HTTP-Server, **`reqwest`** mit `native-tls` für die Upstream-Anfragen
- Eingabeparameter werden über `schemars` als JSON-Schema an den Client gemeldet
- Fehler aus der Upstream-API werden als JSON-RPC-Fehler (`internal_error`) gemeldet, ungültige Parameter als `invalid_params`

## Entwicklung

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo build --release --locked
```

Das Projekt hat aktuell **keine automatisierten Tests**. Beiträge mit Tests sind willkommen.

## Lizenz

MIT. Siehe `LICENSE`. *(Die Datei ist noch nicht im Repository hinterlegt.)*

ALDI und ALDI SÜD sind Marken der jeweiligen Inhaber. Dieses Projekt ist nicht offiziell.
