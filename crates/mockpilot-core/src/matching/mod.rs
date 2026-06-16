pub mod match_result;
pub mod pattern;
pub mod request_matcher;
pub mod trie;

pub use match_result::{MatchResult, WeightedMatchResult};
pub use pattern::StringPattern;
pub use request_matcher::{HttpMethod, RequestPattern, UrlPattern};
pub use trie::{StubRef, StubRouter};
