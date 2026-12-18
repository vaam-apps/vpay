#!/usr/bin/env python3
"""Writes the pages under deploy/dashboards/ from the dashboards the other scripts wrote. Standard library only.

The panel lists are read back from the JSON, so the pages cannot name a panel that does not exist or miss one that
does (a test, `backends/crates/vpay-telemetry/tests/dashboards.rs`, holds both). Run it after the others:
`cargo xtask dashboards` does. Every page stays within 400 tokens (1,600 characters), so a dashboard with many panels
becomes several pages.
"""

import json
from pathlib import Path

from lib import ROOT

DIRECTORY = ROOT / "deploy" / "dashboards"

# (JSON file, page stem)
ORDER = [
    ("vpay-service.json", "service"),
    ("vpay-rails.json", "rails"),
    ("vpay-platform.json", "platform"),
]

# Characters of panel text one page may hold. The page header and footer take about 250 of the 1,600.
BUDGET = 1200

README = """# Dashboards

Three Grafana dashboards for vpay operators. The JSON here is **generated** by the Python scripts in
[`tools/dashboards/`](../../tools/dashboards/) (`cargo xtask dashboards`). Edit the script, never the JSON or these pages:
CI regenerates every file and fails on any difference.

{files}

- [Import them into Grafana](import.md).
- [Alert starting points](alerts.md).

They read the metrics the services export over OpenTelemetry
([`vpay-telemetry`](../../backends/crates/vpay-telemetry/README.md)), once a collector has put them in a
Prometheus-compatible store.

**A panel counts what the code recorded, nothing more.** An empty panel means no such event happened, not that it is
healthy. A rail configured against a stub host reports like a live one, and a rail whose adapter is not written reports
`not_implemented`. No panel says a rail works.
"""

IMPORT = """# Import the dashboards

Needs Grafana 10 or later. In Grafana: *Dashboards, New, Import*, upload each file, pick the Prometheus data source.

From a shell, with a service account token in `GRAFANA_TOKEN` (never in a file of this repository):

```sh
for f in deploy/dashboards/*.json; do
  curl -sS -X POST "$GRAFANA_URL/api/dashboards/db" \\
    -H "Authorization: Bearer $GRAFANA_TOKEN" -H 'Content-Type: application/json' \\
    -d "{\\"dashboard\\": $(cat "$f"), \\"overwrite\\": true}"
done
```

Every dashboard has a **Data source** variable and a **Service** variable (the `job` label, set from `service.name`;
`vpay` unless `OTEL_SERVICE_NAME` says otherwise).

A collector turns the histogram `vpay_http_request_duration_seconds` into `_bucket`, `_count` and `_sum`.

**Unverified:**

- That the deployment's collector and store apply this naming. A store with another scheme needs the queries adjusted.
- That Grafana imports these files on the version a deployment runs. They use only `timeseries`, `stat` and `text` panels.

Back to the [dashboards](README.md).
"""

ALERTS = """# Alert starting points

Alert rules are the operator's; none is shipped. Starting points, from the panel thresholds:

- `Queue behind by`: over 300 s.
- `Oldest overdue delivery`: over 1,800 s.
- `5xx ratio`: over 1% for 10 minutes.
- `Busiest pool in use`: over 90% for 10 minutes.
- `Page-severity errors in the range`: above zero.
- `Deliveries exhausted in the range`: above zero.

Back to the [dashboards](README.md).
"""


def chunks(items):
    """Greedy split of the bullet lines into pages of at most BUDGET characters."""
    pages, current, size = [], [], 0
    for item in items:
        if current and size + len(item) > BUDGET:
            pages.append(current)
            current, size = [], 0
        current.append(item)
        size += len(item) + 1
    if current:
        pages.append(current)
    return pages


def main():
    files = []
    for name, stem in ORDER:
        document = json.loads((DIRECTORY / name).read_text(encoding="utf-8"))
        items = [
            f"- `{p['title']}`: " + (p["options"]["content"] if p["type"] == "text" else p["description"])
            for p in document["panels"]
            if p["type"] not in ("row",)
        ]
        pages = chunks(items)
        names = [f"{stem}.md" if n == 0 else f"{stem}-{n + 1}.md" for n in range(len(pages))]
        for n, (page, page_name) in enumerate(zip(pages, names)):
            title = document["title"] + (f" ({n + 1} of {len(pages)})" if len(pages) > 1 else "")
            nxt = f"Next: [{names[n + 1]}]({names[n + 1]}). " if n + 1 < len(pages) else ""
            intro = f"{document['description']}\n\n" if n == 0 else ""
            text = f"# {title}\n\n{intro}" + "\n".join(page) + f"\n\n{nxt}Back to the [dashboards](README.md).\n"
            (DIRECTORY / page_name).write_text(text, encoding="utf-8")
        links = ", ".join(f"[{page_name}]({page_name})" for page_name in names)
        files.append(f"- [`{name}`]({name}): {document['title']}. Panels: {links}.")
    (DIRECTORY / "README.md").write_text(README.format(files="\n".join(files)), encoding="utf-8")
    (DIRECTORY / "import.md").write_text(IMPORT, encoding="utf-8")
    (DIRECTORY / "alerts.md").write_text(ALERTS, encoding="utf-8")


main()
