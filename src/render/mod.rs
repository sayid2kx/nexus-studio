//! Single source of truth for interactive visual renderables, fence routing,
//! progressive prompt contracts, and structural payload validation.

pub mod registry;
pub mod schema;
pub mod telemetry;

pub use registry::{
    CdnLibraryDef, LIBRARIES, REGISTRY, RenderKind, RenderSlashDef, find_by_fence, find_kind,
    render_section, turn_contracts, visual_holdback_fences,
};
pub use schema::{
    ChartSpec, FinanceSpec, KpiItemSpec, KpiSpec, MAX_POINTS, chart_json_schema, kpi_json_schema,
    validate_chart, validate_finance, validate_kpi, validate_message,
};
pub use telemetry::{
    RenderOutcome, RenderTelemetryEvent, RenderTelemetrySummaryRow, record_render_event,
    telemetry_snapshot,
};
