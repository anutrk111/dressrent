//! Typed driver registry — the single source of truth for which adapter
//! IDs are implemented per category. Startup (API + worker) validates the
//! `*_ADAPTER` selection against this registry; unknown or known-but-
//! unimplemented IDs fail closed. `flow_verified` is always false until
//! real sandbox/live evidence exists — a compiled driver is NOT proof.
use crate::ProviderError;

/// Categories that select a runtime adapter via `<CATEGORY>_ADAPTER`.
pub const CATEGORIES: [&str; 6] = ["OTP", "STORAGE", "PAYMENT", "PAYOUT", "WHATSAPP", "TRYON"];

/// A registered driver ID and whether a real implementation is wired.
#[derive(Debug, Clone, Copy)]
pub struct DriverSpec {
    pub id: &'static str,
    /// True only when a concrete non-mock implementation exists and is
    /// constructed at runtime for this category.
    pub implemented: bool,
}

/// Registered drivers per category. `mock`/`disabled` are always allowed
/// in development/test; release envs reject them via dr-config guards.
/// Real IDs listed with `implemented: false` are recognised names whose
/// driver has not landed — they fail closed, never silently mock.
fn specs(category: &str) -> &'static [DriverSpec] {
    match category {
        // OTP vendor is an open business decision — no real driver yet.
        "OTP" => &[DriverSpec {
            id: "mock",
            implemented: false,
        }],
        // STORAGE env adapter "s3" and Ops Console provider "s3_compatible"
        // both resolve to the same S3Store implementation.
        "STORAGE" => &[
            DriverSpec {
                id: "mock",
                implemented: false,
            },
            DriverSpec {
                id: "s3",
                implemented: true,
            },
            DriverSpec {
                id: "s3_compatible",
                implemented: true,
            },
        ],
        // Razorpay order/webhook/refund driver is implemented (P1).
        // razorpayx is a payout spec only — no driver yet.
        "PAYMENT" => &[
            DriverSpec {
                id: "mock",
                implemented: false,
            },
            DriverSpec {
                id: "razorpay",
                implemented: true,
            },
        ],
        "PAYOUT" => &[
            DriverSpec {
                id: "mock",
                implemented: false,
            },
            DriverSpec {
                id: "razorpayx",
                implemented: false,
            },
        ],
        // Meta WhatsApp Cloud API driver is implemented (P3).
        "WHATSAPP" => &[
            DriverSpec {
                id: "mock",
                implemented: false,
            },
            DriverSpec {
                id: "meta_whatsapp",
                implemented: true,
            },
        ],
        // Try-on vendor undecided; "disabled" is the only non-mock state.
        "TRYON" => &[
            DriverSpec {
                id: "mock",
                implemented: false,
            },
            DriverSpec {
                id: "disabled",
                implemented: false,
            },
        ],
        _ => &[],
    }
}

/// What startup knows about one adapter selection.
#[derive(Debug, Clone)]
pub struct Selection {
    pub category: String,
    pub provider: String,
    /// Whether a concrete implementation exists (mock counts as one only
    /// outside release envs — release guards reject it separately).
    pub implemented: bool,
    /// Whether sandbox/live flow evidence exists. Always false today —
    /// no provider credentials have ever been supplied.
    pub flow_verified: bool,
}

/// Look up a driver spec; `None` = unknown ID for this category.
pub fn spec(category: &str, id: &str) -> Option<DriverSpec> {
    specs(category).iter().copied().find(|s| s.id == id)
}

/// Report the selection status for one category/adapter pair.
pub fn describe(category: &str, id: &str) -> Option<Selection> {
    spec(category, id).map(|s| Selection {
        category: category.to_string(),
        provider: id.to_string(),
        implemented: s.implemented || id == "mock" || id == "disabled",
        flow_verified: false,
    })
}

/// Startup gate: every selected adapter must be a registered,
/// implemented driver for its category. Unknown IDs and recognised-but-
/// unimplemented real drivers both fail closed. `mock`/`disabled` pass
/// here — the dr-config release guard rejects them in staging/prod.
pub fn validate_selection(category: &str, id: &str) -> Result<Selection, ProviderError> {
    match spec(category, id) {
        Some(s) if s.implemented || id == "mock" || id == "disabled" => {
            Ok(describe(category, id).expect("spec implies describe"))
        }
        Some(_) => Err(ProviderError), // known name, driver not implemented
        None => Err(ProviderError),    // unknown driver ID
    }
}

/// Validate a full adapter selection set (one per category). Used by both
/// dr-api and dr-worker so the two processes can never disagree on which
/// drivers are legal.
pub fn validate_adapters<'a>(
    selections: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<Vec<Selection>, ProviderError> {
    selections
        .into_iter()
        .map(|(category, id)| validate_selection(category, id))
        .collect()
}

/// Backwards-compatible shim for tests/callers that only have adapter
/// strings: categories are matched positionally against CATEGORIES.
pub fn validate_registry<'a>(
    adapters: impl IntoIterator<Item = &'a str>,
) -> Result<(), ProviderError> {
    let pairs: Vec<(&'static str, &str)> = CATEGORIES
        .iter()
        .copied()
        .zip(adapters)
        .collect();
    if pairs.len() != CATEGORIES.len() {
        return Err(ProviderError);
    }
    validate_adapters(pairs).map(|_| ())
}
