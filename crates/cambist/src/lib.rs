#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! Unified facade crate for the Agent Economics mechanism-design suite.
//!
//! `cambist` re-exports all 11 modular mechanism crates behind feature flags
//! (all enabled by default), embeds the deterministic `scalepan` CRN/statistics
//! core (`SplitMix64`, `paired_summary`, proper scoring rules, exact Shapley),
//! and provides [`ClearingFloor`], a six-stage pipeline composing `kantor`,
//! `pigou`, `vickrey`, `chow`, `brierbook`, and `wald`.
//!
//! # Quickstart
//!
//! ```rust
//! use cambist::vickrey::{AttributeBid, ScoreAuction};
//!
//! let auction = ScoreAuction::new(100.0, 1.0, 2.0, 1.0, 0.0, 0.70, Some(10.0)).unwrap();
//! let bids = vec![
//!     AttributeBid::new("agent_a", 0.95, 1.5, 14.0).unwrap(),
//!     AttributeBid::new("agent_b", 0.88, 2.2, 11.0).unwrap(),
//! ];
//! let res = auction.clear(&bids).unwrap();
//! assert_eq!(res.winner_id.as_deref(), Some("agent_a"));
//! ```

#[cfg(feature = "vickrey")]
pub use vickrey;

#[cfg(feature = "pigou")]
pub use pigou;

#[cfg(feature = "walras")]
pub use walras;

#[cfg(feature = "harsanyi")]
pub use harsanyi;

#[cfg(feature = "wald")]
pub use wald;

#[cfg(feature = "chow")]
pub use chow;

#[cfg(feature = "weitzman")]
pub use weitzman;

#[cfg(feature = "kantor")]
pub use kantor;

#[cfg(feature = "brierbook")]
pub use brierbook;

#[cfg(feature = "kamenica")]
pub use kamenica;

#[cfg(feature = "deror")]
pub use deror;

#[cfg(feature = "scalepan")]
pub mod scalepan;

#[cfg(feature = "floor")]
pub mod floor;

#[cfg(feature = "floor")]
pub use floor::{
    ClearingFloor, ClearingFloorConfig, ClearingFloorError, ClearingFloorStep, ClearingFloorTask,
};

#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
mod readme_doctests {}
