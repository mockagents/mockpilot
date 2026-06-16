use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::contract::{Contract, ContractValidator, DriftReport};
use std::sync::Arc;
use uuid::Uuid;

use crate::routes::AdminState;

#[derive(serde::Serialize)]
pub struct ContractListResponse {
    pub contracts: Vec<Contract>,
    pub total: u64,
}

pub async fn list_contracts(
    State(state): State<Arc<AdminState>>,
) -> Result<Json<ContractListResponse>, StatusCode> {
    let contracts = state
        .storage
        .contracts
        .get_all()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let total = contracts.len() as u64;
    Ok(Json(ContractListResponse { contracts, total }))
}

pub async fn get_contract(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<Contract>, StatusCode> {
    match state.storage.contracts.get(&id).await {
        Ok(Some(contract)) => Ok(Json(contract)),
        Ok(None) => Err(StatusCode::NOT_FOUND),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

pub async fn create_contract(
    State(state): State<Arc<AdminState>>,
    Json(mut contract): Json<Contract>,
) -> Result<(StatusCode, Json<Contract>), StatusCode> {
    if contract.id == Uuid::nil() {
        contract.id = Uuid::new_v4();
    }
    contract.created_at = chrono::Utc::now();

    state
        .storage
        .contracts
        .insert(&contract)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok((StatusCode::CREATED, Json(contract)))
}

pub async fn validate_contract(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<DriftReport>, StatusCode> {
    let contract = state
        .storage
        .contracts
        .get(&id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    let stubs = state
        .storage
        .stubs
        .get_all()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let report = ContractValidator::validate(&contract, &stubs);
    Ok(Json(report))
}

pub async fn delete_contract(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, StatusCode> {
    let deleted = state
        .storage
        .contracts
        .delete(&id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if deleted {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_contract_list_response_empty() {
        let response = ContractListResponse {
            contracts: vec![],
            total: 0,
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["total"], 0);
        assert!(json["contracts"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_contract_json_roundtrip() {
        let contract = Contract {
            id: Uuid::new_v4(),
            name: "User API Contract".to_string(),
            interactions: vec![],
            source_url: Some("https://api.example.com".to_string()),
            created_at: chrono::Utc::now(),
        };
        let json_str = serde_json::to_string(&contract).unwrap();
        let deserialized: Contract = serde_json::from_str(&json_str).unwrap();
        assert_eq!(deserialized.id, contract.id);
        assert_eq!(deserialized.name, "User API Contract");
        assert_eq!(
            deserialized.source_url,
            Some("https://api.example.com".to_string())
        );
    }

    #[test]
    fn test_contract_list_response_with_contracts() {
        let contract = Contract {
            id: Uuid::new_v4(),
            name: "Payment API".to_string(),
            interactions: vec![],
            source_url: None,
            created_at: chrono::Utc::now(),
        };
        let response = ContractListResponse {
            contracts: vec![contract],
            total: 1,
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["total"], 1);
        assert_eq!(json["contracts"][0]["name"], "Payment API");
    }
}
