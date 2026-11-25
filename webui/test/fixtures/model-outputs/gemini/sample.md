Here is the Gemini benchmark output with a bar chart, KPI metrics, and architecture diagram:

```chart:bar
{
  "version": 1,
  "type": "bar",
  "title": "API Latency by Service",
  "xAxis": "Service",
  "yAxis": "ms",
  "labels": ["Auth", "Catalog", "Checkout"],
  "series": [
    { "name": "P50", "values": [12, 18, 24] },
    { "name": "P99", "values": [38, 52, 74] }
  ]
}
```

```kpi
[
  { "label": "Uptime", "value": "99.98%", "change": "+0.03%", "positive": true, "sparkline": [99.91, 99.95, 99.98] },
  { "label": "Error Rate", "value": "0.04%", "change": "-0.02%", "positive": true }
]
```

```mermaid
flowchart TD
  Client["Web UI"] --> Gateway["Axum API"]
  Gateway --> Engine["ChatEngine"]
```
