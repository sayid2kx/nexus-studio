System architecture and throughput comparison:

```chart:area
{
  "type": "area",
  "title": "SSE Frame Coalescing Throughput",
  "labels": ["T0", "T1", "T2", "T3"],
  "series": [
    { "name": "Frames/sec", "data": [450, 920, 1340, 1680] }
  ]
}
```

```mermaid
sequenceDiagram
  Browser->>Axum: POST /api/message
  Axum-->>Browser: SSE streamDelta
```
