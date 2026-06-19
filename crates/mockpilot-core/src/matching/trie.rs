use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::request_matcher::{HttpMethod, IncomingRequest};
use crate::stub::StubMapping;

pub type StubId = Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StubRef {
    pub id: StubId,
    pub priority: i32,
    pub scenario_name: Option<String>,
    pub required_state: Option<String>,
}

/// Trie-based URL router for O(log n) stub lookup.
///
/// Stubs with exact paths go into the trie. Regex/template stubs are stored
/// separately for linear scan (but this set is typically small).
///
/// This replaces WireMock's O(n) linear scan of ALL stubs on every request.
pub struct StubRouter {
    /// Trie for exact URL path matching
    trie: PathTrie,
    /// Stubs using regex/template URL patterns (linear scan, typically few)
    dynamic_stubs: Vec<(StubId, i32)>,
    /// Index by method for secondary filtering
    method_index: HashMap<HttpMethod, HashSet<StubId>>,
}

struct PathTrie {
    children: HashMap<String, PathTrie>,
    stub_refs: Vec<StubRef>,
}

impl PathTrie {
    fn new() -> Self {
        Self {
            children: HashMap::new(),
            stub_refs: Vec::new(),
        }
    }

    fn insert(&mut self, path: &str, stub_ref: StubRef, sort: bool) {
        let segments: Vec<&str> = path
            .split('/')
            .filter(|s| !s.is_empty())
            .collect();
        self.insert_segments(&segments, stub_ref, sort);
    }

    fn insert_segments(&mut self, segments: &[&str], stub_ref: StubRef, sort: bool) {
        if segments.is_empty() {
            self.stub_refs.push(stub_ref);
            // During bulk rebuild we sort once at the end (see sort_all) to avoid
            // O(N² log N) work; single inserts sort their node immediately.
            if sort {
                self.stub_refs.sort_by_key(|s| s.priority);
            }
            return;
        }

        let child = self
            .children
            .entry(segments[0].to_string())
            .or_insert_with(PathTrie::new);
        child.insert_segments(&segments[1..], stub_ref, sort);
    }

    /// Sort every node's stub_refs by priority. Called once after a bulk rebuild.
    fn sort_all(&mut self) {
        self.stub_refs.sort_by_key(|s| s.priority);
        for child in self.children.values_mut() {
            child.sort_all();
        }
    }

    fn find(&self, path: &str) -> Vec<&StubRef> {
        let segments: Vec<&str> = path
            .split('/')
            .filter(|s| !s.is_empty())
            .collect();
        self.find_segments(&segments)
    }

    fn find_segments(&self, segments: &[&str]) -> Vec<&StubRef> {
        if segments.is_empty() {
            return self.stub_refs.iter().collect();
        }

        match self.children.get(segments[0]) {
            Some(child) => child.find_segments(&segments[1..]),
            None => vec![],
        }
    }

    fn remove(&mut self, path: &str, stub_id: &StubId) -> bool {
        let segments: Vec<&str> = path
            .split('/')
            .filter(|s| !s.is_empty())
            .collect();
        self.remove_segments(&segments, stub_id)
    }

    fn remove_segments(&mut self, segments: &[&str], stub_id: &StubId) -> bool {
        if segments.is_empty() {
            let before = self.stub_refs.len();
            self.stub_refs.retain(|s| s.id != *stub_id);
            return self.stub_refs.len() < before;
        }

        if let Some(child) = self.children.get_mut(segments[0]) {
            let removed = child.remove_segments(&segments[1..], stub_id);
            // Clean up empty nodes
            if child.stub_refs.is_empty() && child.children.is_empty() {
                self.children.remove(segments[0]);
            }
            removed
        } else {
            false
        }
    }

    /// Remove a stub by id without knowing its path. Walks the whole trie and
    /// prunes now-empty nodes. O(n) over trie nodes, used only on delete.
    fn remove_by_id(&mut self, stub_id: &StubId) -> bool {
        let before = self.stub_refs.len();
        self.stub_refs.retain(|s| s.id != *stub_id);
        let mut removed = self.stub_refs.len() < before;

        let mut empty_keys = Vec::new();
        for (key, child) in self.children.iter_mut() {
            if child.remove_by_id(stub_id) {
                removed = true;
            }
            if child.stub_refs.is_empty() && child.children.is_empty() {
                empty_keys.push(key.clone());
            }
        }
        for key in empty_keys {
            self.children.remove(&key);
        }
        removed
    }
}

impl StubRouter {
    pub fn new() -> Self {
        Self {
            trie: PathTrie::new(),
            dynamic_stubs: Vec::new(),
            method_index: HashMap::new(),
        }
    }

    /// Add a stub to the router. Stubs with static paths go into the trie,
    /// dynamic patterns (regex, template) go into the linear scan list.
    pub fn add_stub(&mut self, stub: &StubMapping) {
        self.add_stub_inner(stub, true);
    }

    /// Shared add logic. `sort = false` defers ordering to the caller, used by
    /// `rebuild` to sort once at the end instead of on every insert.
    fn add_stub_inner(&mut self, stub: &StubMapping, sort: bool) {
        let stub_ref = StubRef {
            id: stub.id,
            priority: stub.priority,
            scenario_name: stub.scenario.as_ref().map(|s| s.name.clone()),
            required_state: stub.scenario.as_ref().and_then(|s| s.required_state.clone()),
        };

        // Add to method index
        if let Some(method) = &stub.request.method {
            self.method_index
                .entry(*method)
                .or_default()
                .insert(stub.id);
        }

        // Route to trie or dynamic list based on URL pattern type
        match stub.request.url.static_path() {
            Some(path) => {
                self.trie.insert(path, stub_ref, sort);
            }
            None => {
                self.dynamic_stubs.push((stub.id, stub.priority));
                if sort {
                    self.dynamic_stubs.sort_by_key(|(_, p)| *p);
                }
            }
        }
    }

    /// Remove a stub from the router.
    pub fn remove_stub(&mut self, stub: &StubMapping) {
        // Remove from method index
        if let Some(method) = &stub.request.method {
            if let Some(set) = self.method_index.get_mut(method) {
                set.remove(&stub.id);
            }
        }

        // Try removing from trie first
        if let Some(path) = stub.request.url.static_path() {
            self.trie.remove(path, &stub.id);
        } else {
            self.dynamic_stubs.retain(|(id, _)| *id != stub.id);
        }
    }

    /// Remove a stub from the router by id alone (path not required).
    ///
    /// Useful when removing must happen *after* a successful storage delete and
    /// the original stub mapping is no longer at hand. Removes from the trie,
    /// the dynamic list, and every method-index bucket.
    pub fn remove_stub_by_id(&mut self, id: &StubId) {
        self.trie.remove_by_id(id);
        self.dynamic_stubs.retain(|(sid, _)| sid != id);
        for set in self.method_index.values_mut() {
            set.remove(id);
        }
    }

    /// Find candidate stub IDs that could match the given request.
    /// This narrows down the search space before full pattern matching.
    ///
    /// Returns stub IDs sorted by priority.
    pub fn find_candidates(&self, request: &IncomingRequest) -> Vec<StubId> {
        let path = request.url.split('?').next().unwrap_or(&request.url);
        let mut candidates: Vec<(StubId, i32)> = Vec::new();

        // Tier 1: Exact path lookup from trie — O(depth)
        let trie_matches = self.trie.find(path);
        for stub_ref in trie_matches {
            // Check method index if applicable
            if self.method_matches(&request.method, &stub_ref.id) {
                candidates.push((stub_ref.id, stub_ref.priority));
            }
        }

        // Tier 2: Dynamic stubs (regex, templates) — linear scan of small set
        for (id, priority) in &self.dynamic_stubs {
            if self.method_matches(&request.method, id) {
                candidates.push((*id, *priority));
            }
        }

        // Sort by priority (lower number = higher priority)
        candidates.sort_by_key(|(_, p)| *p);
        candidates.into_iter().map(|(id, _)| id).collect()
    }

    fn method_matches(&self, request_method: &HttpMethod, stub_id: &StubId) -> bool {
        // If stub has ANY method or no method constraint, it matches
        if let Some(any_set) = self.method_index.get(&HttpMethod::Any) {
            if any_set.contains(stub_id) {
                return true;
            }
        }

        // Check if stub matches the request method
        if let Some(method_set) = self.method_index.get(request_method) {
            if method_set.contains(stub_id) {
                return true;
            }
        }

        // If stub wasn't found in any method index, it has no method constraint
        !self
            .method_index
            .values()
            .any(|set| set.contains(stub_id))
    }

    /// Rebuild the entire index from a list of stubs.
    pub fn rebuild(&mut self, stubs: &[StubMapping]) {
        self.trie = PathTrie::new();
        self.dynamic_stubs.clear();
        self.method_index.clear();

        for stub in stubs {
            self.add_stub_inner(stub, false);
        }
        // Sort once after the bulk insert (MP-023).
        self.trie.sort_all();
        self.dynamic_stubs.sort_by_key(|(_, p)| *p);
    }

    pub fn stub_count(&self) -> usize {
        let trie_count = self.count_trie_stubs(&self.trie);
        trie_count + self.dynamic_stubs.len()
    }

    fn count_trie_stubs(&self, node: &PathTrie) -> usize {
        let mut count = node.stub_refs.len();
        for child in node.children.values() {
            count += self.count_trie_stubs(child);
        }
        count
    }
}

impl Default for StubRouter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matching::request_matcher::{RequestPattern, UrlPattern};
    use crate::stub::{ResponseDefinition, StubMapping};
    use std::collections::HashMap;

    fn make_stub(method: HttpMethod, url_path: &str, priority: i32) -> StubMapping {
        StubMapping {
            id: Uuid::new_v4(),
            name: None,
            priority,
            request: RequestPattern {
                method: Some(method),
                url: UrlPattern::UrlPath(url_path.to_string()),
                headers: HashMap::new(),
                query_params: HashMap::new(),
                cookies: HashMap::new(),
                body_patterns: vec![],
                path_params: HashMap::new(),
            },
            response: ResponseDefinition::default(),
            scenario: None,
            metadata: HashMap::new(),
            persistent: true,
            insertion_index: 0,
            hit_count: 0,
            last_hit_at: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }
    }

    fn make_request(method: &str, url: &str) -> IncomingRequest {
        IncomingRequest {
            method: method.parse().unwrap_or(HttpMethod::Any),
            url: url.to_string(),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body: None,
        }
    }

    #[test]
    fn trie_finds_exact_path() {
        let mut router = StubRouter::new();
        let stub = make_stub(HttpMethod::Get, "/api/users", 5);
        let stub_id = stub.id;
        router.add_stub(&stub);

        let candidates = router.find_candidates(&make_request("GET", "/api/users"));
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0], stub_id);
    }

    #[test]
    fn trie_returns_empty_for_no_match() {
        let mut router = StubRouter::new();
        let stub = make_stub(HttpMethod::Get, "/api/users", 5);
        router.add_stub(&stub);

        let candidates = router.find_candidates(&make_request("GET", "/api/posts"));
        assert!(candidates.is_empty());
    }

    #[test]
    fn trie_respects_method() {
        let mut router = StubRouter::new();
        let stub = make_stub(HttpMethod::Post, "/api/users", 5);
        router.add_stub(&stub);

        let candidates = router.find_candidates(&make_request("GET", "/api/users"));
        assert!(candidates.is_empty());

        let candidates = router.find_candidates(&make_request("POST", "/api/users"));
        assert_eq!(candidates.len(), 1);
    }

    #[test]
    fn trie_priority_ordering() {
        let mut router = StubRouter::new();
        let stub1 = make_stub(HttpMethod::Get, "/api/users", 10);
        let stub2 = make_stub(HttpMethod::Get, "/api/users", 1);
        let id2 = stub2.id;
        router.add_stub(&stub1);
        router.add_stub(&stub2);

        let candidates = router.find_candidates(&make_request("GET", "/api/users"));
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0], id2); // Higher priority (lower number) first
    }

    #[test]
    fn remove_stub_works() {
        let mut router = StubRouter::new();
        let stub = make_stub(HttpMethod::Get, "/api/users", 5);
        router.add_stub(&stub);
        assert_eq!(router.stub_count(), 1);

        router.remove_stub(&stub);
        assert_eq!(router.stub_count(), 0);
    }

    #[test]
    fn remove_stub_by_id_works() {
        let mut router = StubRouter::new();
        let stub = make_stub(HttpMethod::Get, "/api/users", 5);
        let id = stub.id;
        router.add_stub(&stub);
        assert_eq!(router.stub_count(), 1);

        router.remove_stub_by_id(&id);
        assert_eq!(router.stub_count(), 0);

        // No longer a candidate, and the method index is cleaned up.
        let candidates = router.find_candidates(&make_request("GET", "/api/users"));
        assert!(candidates.is_empty());

        // Removing an unknown id is a no-op.
        router.remove_stub_by_id(&Uuid::new_v4());
        assert_eq!(router.stub_count(), 0);
    }

    #[test]
    fn rebuild_clears_and_reindexes() {
        let mut router = StubRouter::new();
        let stub1 = make_stub(HttpMethod::Get, "/api/users", 5);
        let stub2 = make_stub(HttpMethod::Post, "/api/posts", 5);
        router.add_stub(&stub1);

        router.rebuild(std::slice::from_ref(&stub2));
        assert_eq!(router.stub_count(), 1);

        let candidates = router.find_candidates(&make_request("GET", "/api/users"));
        assert!(candidates.is_empty());

        let candidates = router.find_candidates(&make_request("POST", "/api/posts"));
        assert_eq!(candidates.len(), 1);
    }
}
