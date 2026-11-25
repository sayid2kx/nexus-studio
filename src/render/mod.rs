//! Single source of truth for interactive visual renderables, fence routing,
//! progressive prompt contracts, and structural payload validation.

pub mod registry;

pub use registry::{
    REGISTRY, RenderKind, RenderSlashDef, find_by_fence, find_kind, render_section,
    turn_contracts, visual_holdback_fences,
};
