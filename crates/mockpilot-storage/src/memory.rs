use async_trait::async_trait;
use chrono::{DateTime, Utc};
use mockpilot_core::contract::Contract;
use mockpilot_core::journal::ServeEvent;
use mockpilot_core::scenario::Scenario;
use mockpilot_core::stub::graphql::GraphqlStub;
use mockpilot_core::stub::grpc::GrpcStub;
use mockpilot_core::stub::sse::SseStub;
use mockpilot_core::stub::websocket::WebSocketStub;
use mockpilot_core::stub::StubMapping;
use std::collections::HashMap;
use std::sync::RwLock;
use uuid::Uuid;

use crate::traits::*;

/// In-memory storage for testing and ephemeral usage.
pub struct InMemoryStubStore {
    stubs: RwLock<HashMap<Uuid, StubMapping>>,
}

impl InMemoryStubStore {
    pub fn new() -> Self {
        Self {
            stubs: RwLock::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl StubStore for InMemoryStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<StubMapping>> {
        Ok(self
            .stubs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned())
    }

    async fn get_all(&self) -> StorageResult<Vec<StubMapping>> {
        let stubs = self.stubs.read().unwrap_or_else(|e| e.into_inner());
        let mut list: Vec<_> = stubs.values().cloned().collect();
        list.sort_by(|a, b| {
            a.priority
                .cmp(&b.priority)
                .then(a.insertion_index.cmp(&b.insertion_index))
        });
        Ok(list)
    }

    async fn get_by_ids(&self, ids: &[Uuid]) -> StorageResult<Vec<StubMapping>> {
        let store = self.stubs.read().unwrap_or_else(|e| e.into_inner());
        Ok(ids.iter().filter_map(|id| store.get(id).cloned()).collect())
    }

    async fn insert(&self, stub: &StubMapping) -> StorageResult<()> {
        self.stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(stub.id, stub.clone());
        Ok(())
    }

    async fn update(&self, stub: &StubMapping) -> StorageResult<()> {
        self.stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(stub.id, stub.clone());
        Ok(())
    }

    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        Ok(self
            .stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .is_some())
    }

    async fn clear(&self) -> StorageResult<()> {
        self.stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        Ok(())
    }

    async fn count(&self) -> StorageResult<u64> {
        Ok(self.stubs.read().unwrap_or_else(|e| e.into_inner()).len() as u64)
    }

    async fn insert_batch(&self, stubs: &[StubMapping]) -> StorageResult<()> {
        let mut store = self.stubs.write().unwrap_or_else(|e| e.into_inner());
        for stub in stubs {
            store.insert(stub.id, stub.clone());
        }
        Ok(())
    }

    async fn delete_batch(&self, ids: &[Uuid]) -> StorageResult<u64> {
        let mut store = self.stubs.write().unwrap_or_else(|e| e.into_inner());
        let mut deleted = 0u64;
        for id in ids {
            if store.remove(id).is_some() {
                deleted += 1;
            }
        }
        Ok(deleted)
    }
}

pub struct InMemoryJournalStore {
    events: RwLock<Vec<ServeEvent>>,
}

impl InMemoryJournalStore {
    pub fn new() -> Self {
        Self {
            events: RwLock::new(Vec::new()),
        }
    }
}

#[async_trait]
impl JournalStore for InMemoryJournalStore {
    async fn add(&self, event: &ServeEvent) -> StorageResult<()> {
        self.events
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .push(event.clone());
        Ok(())
    }

    async fn get(&self, id: &Uuid) -> StorageResult<Option<ServeEvent>> {
        Ok(self
            .events
            .read()
            .unwrap()
            .iter()
            .find(|e| e.id == *id)
            .cloned())
    }

    async fn get_recent(&self, limit: u64, offset: u64) -> StorageResult<Vec<ServeEvent>> {
        let events = self.events.read().unwrap_or_else(|e| e.into_inner());
        let total = events.len();
        let start = total.saturating_sub((offset + limit) as usize);
        let end = total.saturating_sub(offset as usize);
        Ok(events[start..end].iter().rev().cloned().collect())
    }

    async fn count(&self) -> StorageResult<u64> {
        Ok(self.events.read().unwrap_or_else(|e| e.into_inner()).len() as u64)
    }

    async fn clear(&self) -> StorageResult<()> {
        self.events
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        Ok(())
    }

    async fn find_by_url(&self, url_pattern: &str) -> StorageResult<Vec<ServeEvent>> {
        let events = self.events.read().unwrap_or_else(|e| e.into_inner());
        Ok(events
            .iter()
            .filter(|e| e.request.url.contains(url_pattern))
            .cloned()
            .collect())
    }

    async fn find_by_stub_id(&self, stub_id: &Uuid) -> StorageResult<Vec<ServeEvent>> {
        let events = self.events.read().unwrap_or_else(|e| e.into_inner());
        Ok(events
            .iter()
            .filter(|e| e.stub_id.as_ref() == Some(stub_id))
            .cloned()
            .collect())
    }

    async fn find_by_time_range(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> StorageResult<Vec<ServeEvent>> {
        let events = self.events.read().unwrap_or_else(|e| e.into_inner());
        Ok(events
            .iter()
            .filter(|e| e.timestamp >= from && e.timestamp <= to)
            .cloned()
            .collect())
    }

    async fn evict_oldest(&self, max_entries: u64) -> StorageResult<u64> {
        let mut events = self.events.write().unwrap_or_else(|e| e.into_inner());
        let len = events.len();
        if len as u64 <= max_entries {
            return Ok(0);
        }
        let to_remove = len - max_entries as usize;
        events.drain(..to_remove);
        Ok(to_remove as u64)
    }
}

pub struct InMemoryScenarioStore {
    scenarios: RwLock<HashMap<String, Scenario>>,
}

impl InMemoryScenarioStore {
    pub fn new() -> Self {
        Self {
            scenarios: RwLock::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl ScenarioStore for InMemoryScenarioStore {
    async fn get(&self, name: &str) -> StorageResult<Option<Scenario>> {
        Ok(self
            .scenarios
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
            .cloned())
    }

    async fn get_all(&self) -> StorageResult<Vec<Scenario>> {
        Ok(self
            .scenarios
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect())
    }

    async fn set_state(&self, name: &str, state: &str) -> StorageResult<()> {
        if let Some(scenario) = self
            .scenarios
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(name)
        {
            scenario.transition_to(state);
        }
        Ok(())
    }

    async fn reset(&self, name: &str) -> StorageResult<()> {
        if let Some(scenario) = self
            .scenarios
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(name)
        {
            scenario.reset();
        }
        Ok(())
    }

    async fn reset_all(&self) -> StorageResult<()> {
        for scenario in self
            .scenarios
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .values_mut()
        {
            scenario.reset();
        }
        Ok(())
    }

    async fn create_or_update(&self, scenario: &Scenario) -> StorageResult<()> {
        self.scenarios
            .write()
            .unwrap()
            .insert(scenario.name.clone(), scenario.clone());
        Ok(())
    }
}

pub struct InMemoryContractStore {
    contracts: RwLock<HashMap<Uuid, Contract>>,
}

impl InMemoryContractStore {
    pub fn new() -> Self {
        Self {
            contracts: RwLock::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl ContractStore for InMemoryContractStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<Contract>> {
        Ok(self
            .contracts
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned())
    }

    async fn get_all(&self) -> StorageResult<Vec<Contract>> {
        Ok(self
            .contracts
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect())
    }

    async fn insert(&self, contract: &Contract) -> StorageResult<()> {
        self.contracts
            .write()
            .unwrap()
            .insert(contract.id, contract.clone());
        Ok(())
    }

    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        Ok(self
            .contracts
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .is_some())
    }
}

pub struct InMemorySseStubStore {
    stubs: RwLock<HashMap<Uuid, SseStub>>,
}

impl InMemorySseStubStore {
    pub fn new() -> Self {
        Self {
            stubs: RwLock::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl crate::traits::SseStubStore for InMemorySseStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<SseStub>> {
        Ok(self
            .stubs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned())
    }

    async fn get_all(&self) -> StorageResult<Vec<SseStub>> {
        Ok(self
            .stubs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect())
    }

    async fn insert(&self, stub: &SseStub) -> StorageResult<()> {
        self.stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(stub.id, stub.clone());
        Ok(())
    }

    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        Ok(self
            .stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .is_some())
    }

    async fn find_by_url(&self, url: &str) -> StorageResult<Vec<SseStub>> {
        let stubs = self.stubs.read().unwrap_or_else(|e| e.into_inner());
        Ok(stubs
            .values()
            .filter(|s| s.matches_url(url))
            .cloned()
            .collect())
    }

    async fn clear(&self) -> StorageResult<()> {
        self.stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        Ok(())
    }
}

pub struct InMemoryWebSocketStubStore {
    stubs: RwLock<HashMap<Uuid, WebSocketStub>>,
}

impl InMemoryWebSocketStubStore {
    pub fn new() -> Self {
        Self {
            stubs: RwLock::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl crate::traits::WebSocketStubStore for InMemoryWebSocketStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<WebSocketStub>> {
        Ok(self
            .stubs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned())
    }

    async fn get_all(&self) -> StorageResult<Vec<WebSocketStub>> {
        Ok(self
            .stubs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect())
    }

    async fn insert(&self, stub: &WebSocketStub) -> StorageResult<()> {
        self.stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(stub.id, stub.clone());
        Ok(())
    }

    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        Ok(self
            .stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .is_some())
    }

    async fn find_by_url(&self, url: &str) -> StorageResult<Vec<WebSocketStub>> {
        let stubs = self.stubs.read().unwrap_or_else(|e| e.into_inner());
        Ok(stubs
            .values()
            .filter(|s| s.matches_url(url))
            .cloned()
            .collect())
    }

    async fn clear(&self) -> StorageResult<()> {
        self.stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        Ok(())
    }
}

pub struct InMemoryGraphqlStubStore {
    stubs: RwLock<HashMap<Uuid, GraphqlStub>>,
}

impl InMemoryGraphqlStubStore {
    pub fn new() -> Self {
        Self {
            stubs: RwLock::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl crate::traits::GraphqlStubStore for InMemoryGraphqlStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<GraphqlStub>> {
        Ok(self
            .stubs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned())
    }

    async fn get_all(&self) -> StorageResult<Vec<GraphqlStub>> {
        Ok(self
            .stubs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect())
    }

    async fn insert(&self, stub: &GraphqlStub) -> StorageResult<()> {
        self.stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(stub.id, stub.clone());
        Ok(())
    }

    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        Ok(self
            .stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .is_some())
    }

    async fn clear(&self) -> StorageResult<()> {
        self.stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        Ok(())
    }
}

pub struct InMemoryGrpcStubStore {
    stubs: RwLock<HashMap<Uuid, GrpcStub>>,
}

impl InMemoryGrpcStubStore {
    pub fn new() -> Self {
        Self {
            stubs: RwLock::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl crate::traits::GrpcStubStore for InMemoryGrpcStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<GrpcStub>> {
        Ok(self
            .stubs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned())
    }

    async fn get_all(&self) -> StorageResult<Vec<GrpcStub>> {
        Ok(self
            .stubs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect())
    }

    async fn insert(&self, stub: &GrpcStub) -> StorageResult<()> {
        self.stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(stub.id, stub.clone());
        Ok(())
    }

    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        Ok(self
            .stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .is_some())
    }

    async fn find_by_service_method(
        &self,
        service: &str,
        method: &str,
    ) -> StorageResult<Vec<GrpcStub>> {
        let stubs = self.stubs.read().unwrap_or_else(|e| e.into_inner());
        Ok(stubs
            .values()
            .filter(|s| s.service == service && s.method == method)
            .cloned()
            .collect())
    }

    async fn clear(&self) -> StorageResult<()> {
        self.stubs
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        Ok(())
    }
}

// `new()`-equivalent Default impls (these stores have no configuration).
impl Default for InMemoryStubStore {
    fn default() -> Self {
        Self::new()
    }
}
impl Default for InMemoryJournalStore {
    fn default() -> Self {
        Self::new()
    }
}
impl Default for InMemoryScenarioStore {
    fn default() -> Self {
        Self::new()
    }
}
impl Default for InMemoryContractStore {
    fn default() -> Self {
        Self::new()
    }
}
impl Default for InMemorySseStubStore {
    fn default() -> Self {
        Self::new()
    }
}
impl Default for InMemoryWebSocketStubStore {
    fn default() -> Self {
        Self::new()
    }
}
impl Default for InMemoryGraphqlStubStore {
    fn default() -> Self {
        Self::new()
    }
}
impl Default for InMemoryGrpcStubStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Create a complete in-memory storage instance.
pub fn create_memory_storage() -> crate::Storage {
    crate::Storage {
        isolation: ResetIsolation::default(),
        reset_backend: ResetBackend::Memory,
        stubs: Box::new(InMemoryStubStore::new()),
        journal: Box::new(InMemoryJournalStore::new()),
        scenarios: Box::new(InMemoryScenarioStore::new()),
        contracts: Box::new(InMemoryContractStore::new()),
        sse_stubs: Box::new(InMemorySseStubStore::new()),
        websocket_stubs: Box::new(InMemoryWebSocketStubStore::new()),
        graphql_stubs: Box::new(InMemoryGraphqlStubStore::new()),
        grpc_stubs: Box::new(InMemoryGrpcStubStore::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use mockpilot_core::contract::Contract;
    use mockpilot_core::journal::{RecordedRequest, ServeEvent};
    use mockpilot_core::matching::{HttpMethod, RequestPattern, UrlPattern};
    use mockpilot_core::scenario::Scenario;
    use mockpilot_core::stub::graphql::GraphqlStub;
    use mockpilot_core::stub::grpc::GrpcStub;
    use mockpilot_core::stub::sse::SseStub;
    use mockpilot_core::stub::websocket::WebSocketStub;
    use mockpilot_core::stub::{ResponseDefinition, StubMapping};
    use std::collections::HashMap;
    use uuid::Uuid;

    fn make_stub(url: &str) -> StubMapping {
        let request = RequestPattern {
            method: Some(HttpMethod::Get),
            url: UrlPattern::UrlPath(url.to_string()),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        };
        StubMapping::new(request, ResponseDefinition::default())
    }

    fn make_event(url: &str) -> ServeEvent {
        ServeEvent {
            id: Uuid::new_v4(),
            stub_id: Some(Uuid::new_v4()),
            request: RecordedRequest {
                method: "GET".to_string(),
                url: url.to_string(),
                headers: HashMap::new(),
                query_params: HashMap::new(),
                body: None,
            },
            response: None,
            was_matched: true,
            match_result: None,
            timestamp: Utc::now(),
            duration_ms: Some(10),
        }
    }

    // ---- StubStore tests ----

    #[tokio::test]
    async fn test_stub_insert_and_get() {
        let store = InMemoryStubStore::new();
        let stub = make_stub("/api/test");
        store.insert(&stub).await.unwrap();

        let retrieved = store.get(&stub.id).await.unwrap();
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().id, stub.id);
    }

    #[tokio::test]
    async fn test_stub_get_all_sorted() {
        let store = InMemoryStubStore::new();
        let mut stub_high = make_stub("/api/high");
        stub_high.priority = 10;
        let mut stub_low = make_stub("/api/low");
        stub_low.priority = 1;

        store.insert(&stub_high).await.unwrap();
        store.insert(&stub_low).await.unwrap();

        let all = store.get_all().await.unwrap();
        assert_eq!(all.len(), 2);
        // Lower priority number comes first
        assert_eq!(all[0].priority, 1);
        assert_eq!(all[1].priority, 10);
    }

    #[tokio::test]
    async fn test_stub_update() {
        let store = InMemoryStubStore::new();
        let mut stub = make_stub("/api/test");
        store.insert(&stub).await.unwrap();

        stub.name = Some("updated-name".to_string());
        store.update(&stub).await.unwrap();

        let retrieved = store.get(&stub.id).await.unwrap().unwrap();
        assert_eq!(retrieved.name, Some("updated-name".to_string()));
    }

    #[tokio::test]
    async fn test_stub_delete() {
        let store = InMemoryStubStore::new();
        let stub = make_stub("/api/test");
        store.insert(&stub).await.unwrap();

        let deleted = store.delete(&stub.id).await.unwrap();
        assert!(deleted);

        let retrieved = store.get(&stub.id).await.unwrap();
        assert!(retrieved.is_none());

        // Deleting again returns false
        let deleted_again = store.delete(&stub.id).await.unwrap();
        assert!(!deleted_again);
    }

    #[tokio::test]
    async fn test_stub_clear_and_count() {
        let store = InMemoryStubStore::new();
        store.insert(&make_stub("/api/1")).await.unwrap();
        store.insert(&make_stub("/api/2")).await.unwrap();
        store.insert(&make_stub("/api/3")).await.unwrap();

        assert_eq!(store.count().await.unwrap(), 3);

        store.clear().await.unwrap();
        assert_eq!(store.count().await.unwrap(), 0);
    }

    #[tokio::test]
    async fn test_stub_get_by_ids() {
        let store = InMemoryStubStore::new();
        let s1 = make_stub("/a");
        let s2 = make_stub("/b");
        let s3 = make_stub("/c");
        store.insert(&s1).await.unwrap();
        store.insert(&s2).await.unwrap();
        store.insert(&s3).await.unwrap();

        let missing = Uuid::new_v4();
        let got = store.get_by_ids(&[s1.id, s3.id, missing]).await.unwrap();
        assert_eq!(got.len(), 2); // missing id omitted
        let ids: Vec<Uuid> = got.iter().map(|s| s.id).collect();
        assert!(ids.contains(&s1.id) && ids.contains(&s3.id));

        assert!(store.get_by_ids(&[]).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn test_stub_batch_operations() {
        let store = InMemoryStubStore::new();
        let stubs = vec![
            make_stub("/api/1"),
            make_stub("/api/2"),
            make_stub("/api/3"),
        ];
        let ids: Vec<Uuid> = stubs.iter().map(|s| s.id).collect();

        store.insert_batch(&stubs).await.unwrap();
        assert_eq!(store.count().await.unwrap(), 3);

        let deleted = store.delete_batch(&ids[0..2]).await.unwrap();
        assert_eq!(deleted, 2);
        assert_eq!(store.count().await.unwrap(), 1);

        // Remaining stub should be the third one
        let remaining = store.get(&ids[2]).await.unwrap();
        assert!(remaining.is_some());
    }

    // ---- JournalStore tests ----

    #[tokio::test]
    async fn test_journal_add_and_get() {
        let store = InMemoryJournalStore::new();
        let event = make_event("/api/test");
        store.add(&event).await.unwrap();

        let retrieved = store.get(&event.id).await.unwrap();
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().id, event.id);
    }

    #[tokio::test]
    async fn test_journal_get_recent() {
        let store = InMemoryJournalStore::new();
        for i in 0..5 {
            let mut event = make_event(&format!("/api/{}", i));
            // Ensure distinct timestamps by using a small offset
            event.timestamp = Utc::now();
            store.add(&event).await.unwrap();
        }

        let recent = store.get_recent(2, 0).await.unwrap();
        assert_eq!(recent.len(), 2);
        // Most recent first (reversed order)
        assert!(recent[0].request.url.contains("/api/4"));
        assert!(recent[1].request.url.contains("/api/3"));
    }

    #[tokio::test]
    async fn test_journal_count_and_clear() {
        let store = InMemoryJournalStore::new();
        store.add(&make_event("/api/1")).await.unwrap();
        store.add(&make_event("/api/2")).await.unwrap();
        store.add(&make_event("/api/3")).await.unwrap();

        assert_eq!(store.count().await.unwrap(), 3);

        store.clear().await.unwrap();
        assert_eq!(store.count().await.unwrap(), 0);
    }

    #[tokio::test]
    async fn test_journal_find_by_url() {
        let store = InMemoryJournalStore::new();
        store.add(&make_event("/api/users")).await.unwrap();
        store.add(&make_event("/api/orders")).await.unwrap();
        store.add(&make_event("/api/users/123")).await.unwrap();

        let found = store.find_by_url("users").await.unwrap();
        assert_eq!(found.len(), 2);
    }

    #[tokio::test]
    async fn test_journal_evict_oldest() {
        let store = InMemoryJournalStore::new();
        for i in 0..5 {
            store
                .add(&make_event(&format!("/api/{}", i)))
                .await
                .unwrap();
        }

        let evicted = store.evict_oldest(3).await.unwrap();
        assert_eq!(evicted, 2);
        assert_eq!(store.count().await.unwrap(), 3);

        // The oldest 2 (indices 0,1) should be gone; remaining should be /api/2, /api/3, /api/4
        let recent = store.get_recent(3, 0).await.unwrap();
        assert!(recent[0].request.url.contains("/api/4"));
        assert!(recent[2].request.url.contains("/api/2"));
    }

    // ---- ScenarioStore tests ----

    #[tokio::test]
    async fn test_scenario_create_and_get() {
        let store = InMemoryScenarioStore::new();
        let scenario = Scenario::new("test-scenario");
        store.create_or_update(&scenario).await.unwrap();

        let retrieved = store.get("test-scenario").await.unwrap();
        assert!(retrieved.is_some());
        let s = retrieved.unwrap();
        assert_eq!(s.name, "test-scenario");
        assert_eq!(s.current_state, "Started");
    }

    #[tokio::test]
    async fn test_scenario_set_state_and_reset() {
        let store = InMemoryScenarioStore::new();
        let scenario = Scenario::new("test-scenario");
        store.create_or_update(&scenario).await.unwrap();

        store.set_state("test-scenario", "Active").await.unwrap();
        let s = store.get("test-scenario").await.unwrap().unwrap();
        assert_eq!(s.current_state, "Active");

        store.reset("test-scenario").await.unwrap();
        let s = store.get("test-scenario").await.unwrap().unwrap();
        assert_eq!(s.current_state, "Started");
    }

    #[tokio::test]
    async fn test_scenario_reset_all() {
        let store = InMemoryScenarioStore::new();
        let s1 = Scenario::new("scenario-1");
        let s2 = Scenario::new("scenario-2");
        store.create_or_update(&s1).await.unwrap();
        store.create_or_update(&s2).await.unwrap();

        store.set_state("scenario-1", "Step2").await.unwrap();
        store.set_state("scenario-2", "Step3").await.unwrap();

        store.reset_all().await.unwrap();

        let r1 = store.get("scenario-1").await.unwrap().unwrap();
        let r2 = store.get("scenario-2").await.unwrap().unwrap();
        assert_eq!(r1.current_state, "Started");
        assert_eq!(r2.current_state, "Started");
    }

    // ---- ContractStore tests ----

    #[tokio::test]
    async fn test_contract_insert_get_delete() {
        let store = InMemoryContractStore::new();
        let contract = Contract {
            id: Uuid::new_v4(),
            name: "test-contract".to_string(),
            interactions: vec![],
            source_url: None,
            created_at: Utc::now(),
        };

        store.insert(&contract).await.unwrap();

        let retrieved = store.get(&contract.id).await.unwrap();
        assert!(retrieved.is_some());
        let c = retrieved.unwrap();
        assert_eq!(c.name, "test-contract");
        assert!(c.interactions.is_empty());

        let deleted = store.delete(&contract.id).await.unwrap();
        assert!(deleted);
        let gone = store.get(&contract.id).await.unwrap();
        assert!(gone.is_none());
    }

    #[tokio::test]
    async fn test_contract_get_all() {
        let store = InMemoryContractStore::new();
        let c1 = Contract {
            id: Uuid::new_v4(),
            name: "contract-1".to_string(),
            interactions: vec![],
            source_url: None,
            created_at: Utc::now(),
        };
        let c2 = Contract {
            id: Uuid::new_v4(),
            name: "contract-2".to_string(),
            interactions: vec![],
            source_url: Some("http://example.com".to_string()),
            created_at: Utc::now(),
        };

        store.insert(&c1).await.unwrap();
        store.insert(&c2).await.unwrap();

        let all = store.get_all().await.unwrap();
        assert_eq!(all.len(), 2);
    }

    // ---- SseStubStore tests ----

    #[tokio::test]
    async fn test_sse_stub_crud() {
        let store = InMemorySseStubStore::new();
        let stub = SseStub::new("/events/stream".to_string());
        let id = stub.id;

        store.insert(&stub).await.unwrap();

        let all = store.get_all().await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].url_pattern, "/events/stream");

        let retrieved = store.get(&id).await.unwrap();
        assert!(retrieved.is_some());

        let deleted = store.delete(&id).await.unwrap();
        assert!(deleted);

        let all_after = store.get_all().await.unwrap();
        assert!(all_after.is_empty());
    }

    // ---- WebSocketStubStore tests ----

    #[tokio::test]
    async fn test_websocket_stub_crud() {
        let store = InMemoryWebSocketStubStore::new();
        let stub = WebSocketStub::new("/ws/chat".to_string());
        let id = stub.id;

        store.insert(&stub).await.unwrap();

        let all = store.get_all().await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].url_pattern, "/ws/chat");

        let found = store.find_by_url("/ws/chat").await.unwrap();
        assert_eq!(found.len(), 1);

        let deleted = store.delete(&id).await.unwrap();
        assert!(deleted);

        let all_after = store.get_all().await.unwrap();
        assert!(all_after.is_empty());
    }

    // ---- GraphqlStubStore tests ----

    #[tokio::test]
    async fn test_graphql_stub_crud() {
        let store = InMemoryGraphqlStubStore::new();
        let stub = GraphqlStub::new(ResponseDefinition::default());
        let id = stub.id;

        store.insert(&stub).await.unwrap();

        let all = store.get_all().await.unwrap();
        assert_eq!(all.len(), 1);

        let retrieved = store.get(&id).await.unwrap();
        assert!(retrieved.is_some());

        let deleted = store.delete(&id).await.unwrap();
        assert!(deleted);

        let all_after = store.get_all().await.unwrap();
        assert!(all_after.is_empty());
    }

    // ---- GrpcStubStore tests ----

    #[tokio::test]
    async fn test_grpc_stub_crud_and_find() {
        let store = InMemoryGrpcStubStore::new();
        let stub = GrpcStub::new(
            "mypackage.UserService".to_string(),
            "GetUser".to_string(),
            serde_json::json!({"id": "123", "name": "Alice"}),
        );
        let id = stub.id;

        store.insert(&stub).await.unwrap();

        let all = store.get_all().await.unwrap();
        assert_eq!(all.len(), 1);

        let found = store
            .find_by_service_method("mypackage.UserService", "GetUser")
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].service, "mypackage.UserService");
        assert_eq!(found[0].method, "GetUser");

        // No match for wrong service/method
        let not_found = store
            .find_by_service_method("mypackage.UserService", "DeleteUser")
            .await
            .unwrap();
        assert!(not_found.is_empty());

        let deleted = store.delete(&id).await.unwrap();
        assert!(deleted);

        let all_after = store.get_all().await.unwrap();
        assert!(all_after.is_empty());
    }

    // ---- Concurrent access tests ----

    #[tokio::test]
    async fn test_concurrent_stub_inserts() {
        use std::sync::Arc;
        let store = Arc::new(InMemoryStubStore::new());
        let mut handles = vec![];
        for i in 0..50 {
            let s = store.clone();
            handles.push(tokio::spawn(async move {
                let stub = make_stub(&format!("/api/item/{}", i));
                s.insert(&stub).await.unwrap();
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        assert_eq!(store.count().await.unwrap(), 50);
    }

    #[tokio::test]
    async fn test_concurrent_read_write() {
        use std::sync::Arc;
        let store = Arc::new(InMemoryStubStore::new());
        // Insert 10 stubs first
        for i in 0..10 {
            let stub = make_stub(&format!("/api/initial/{}", i));
            store.insert(&stub).await.unwrap();
        }

        let mut handles = vec![];
        // Spawn 20 readers
        for _ in 0..20 {
            let s = store.clone();
            handles.push(tokio::spawn(async move {
                let _all = s.get_all().await.unwrap();
            }));
        }
        // Spawn 10 writers
        for i in 0..10 {
            let s = store.clone();
            handles.push(tokio::spawn(async move {
                let stub = make_stub(&format!("/api/new/{}", i));
                s.insert(&stub).await.unwrap();
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        assert_eq!(store.count().await.unwrap(), 20);
    }

    #[tokio::test]
    async fn test_concurrent_journal_add_and_count() {
        use std::sync::Arc;
        let store = Arc::new(InMemoryJournalStore::new());
        let mut handles = vec![];
        for i in 0..100 {
            let s = store.clone();
            handles.push(tokio::spawn(async move {
                let event = make_event(&format!("/api/event/{}", i));
                s.add(&event).await.unwrap();
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        assert_eq!(store.count().await.unwrap(), 100);
    }

    #[tokio::test]
    async fn test_concurrent_scenario_transitions() {
        use std::sync::Arc;
        let store = Arc::new(InMemoryScenarioStore::new());
        let scenario = Scenario::new("concurrent-test".to_string());
        store.create_or_update(&scenario).await.unwrap();

        let mut handles = vec![];
        for i in 0..20 {
            let s = store.clone();
            handles.push(tokio::spawn(async move {
                s.set_state("concurrent-test", &format!("state-{}", i))
                    .await
                    .unwrap();
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        let result = store.get("concurrent-test").await.unwrap();
        assert!(result.is_some());
        let scenario = result.unwrap();
        assert!(scenario.current_state.starts_with("state-"));
    }

    // ---- Journal eviction edge cases ----

    #[tokio::test]
    async fn test_evict_with_max_zero() {
        let store = InMemoryJournalStore::new();
        for i in 0..3 {
            store
                .add(&make_event(&format!("/api/evict/{}", i)))
                .await
                .unwrap();
        }
        let evicted = store.evict_oldest(0).await.unwrap();
        assert_eq!(evicted, 3);
        assert_eq!(store.count().await.unwrap(), 0);
    }

    #[tokio::test]
    async fn test_evict_when_empty() {
        let store = InMemoryJournalStore::new();
        let evicted = store.evict_oldest(10).await.unwrap();
        assert_eq!(evicted, 0);
    }

    #[tokio::test]
    async fn test_get_recent_offset_exceeds_total() {
        let store = InMemoryJournalStore::new();
        for i in 0..3 {
            store
                .add(&make_event(&format!("/api/offset/{}", i)))
                .await
                .unwrap();
        }
        let recent = store.get_recent(10, 100).await.unwrap();
        assert!(recent.is_empty());
    }

    #[tokio::test]
    async fn test_get_recent_with_limit_zero() {
        let store = InMemoryJournalStore::new();
        for i in 0..3 {
            store
                .add(&make_event(&format!("/api/limit/{}", i)))
                .await
                .unwrap();
        }
        let recent = store.get_recent(0, 0).await.unwrap();
        assert!(recent.is_empty());
    }
}
