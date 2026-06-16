use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub description: Option<String>,
    pub db_path: String,
    pub created_at: String,
    pub is_active: bool,
}

pub struct ProjectManager {
    projects_dir: PathBuf,
    active_project: Option<String>,
}

impl ProjectManager {
    pub fn new() -> Self {
        let projects_dir = dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".mockpilot")
            .join("projects");
        std::fs::create_dir_all(&projects_dir).ok();
        Self {
            projects_dir,
            active_project: None,
        }
    }

    pub fn list_projects(&self) -> Vec<Project> {
        let mut projects = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&self.projects_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map_or(false, |e| e == "db") {
                    let name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("unknown")
                        .to_string();

                    // Try to load metadata from companion JSON file
                    let meta_path = self.projects_dir.join(format!("{}.json", name));
                    let (description, created_at) = if meta_path.exists() {
                        if let Ok(contents) = std::fs::read_to_string(&meta_path) {
                            if let Ok(meta) = serde_json::from_str::<serde_json::Value>(&contents)
                            {
                                (
                                    meta.get("description")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.to_string()),
                                    meta.get("created_at")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default()
                                        .to_string(),
                                )
                            } else {
                                (None, String::new())
                            }
                        } else {
                            (None, String::new())
                        }
                    } else {
                        // Fall back to filesystem metadata
                        let created_at = entry
                            .metadata()
                            .and_then(|m| m.created())
                            .map(|t| format!("{:?}", t))
                            .unwrap_or_default();
                        (None, created_at)
                    };

                    projects.push(Project {
                        name: name.clone(),
                        description,
                        db_path: path.to_string_lossy().to_string(),
                        created_at,
                        is_active: self.active_project.as_ref() == Some(&name),
                    });
                }
            }
        }
        projects
    }

    pub fn create_project(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<Project, String> {
        let db_path = self.projects_dir.join(format!("{}.db", name));
        if db_path.exists() {
            return Err(format!("Project '{}' already exists", name));
        }
        // Touch the file to create it
        std::fs::File::create(&db_path).map_err(|e| e.to_string())?;

        // Write metadata
        let meta_path = self.projects_dir.join(format!("{}.json", name));
        let now = chrono::Utc::now().to_rfc3339();
        let meta = serde_json::json!({
            "name": name,
            "description": description,
            "created_at": now,
        });
        std::fs::write(&meta_path, serde_json::to_string_pretty(&meta).unwrap())
            .map_err(|e| e.to_string())?;

        Ok(Project {
            name: name.to_string(),
            description: description.map(|s| s.to_string()),
            db_path: db_path.to_string_lossy().to_string(),
            created_at: now,
            is_active: false,
        })
    }

    pub fn delete_project(&self, name: &str) -> Result<(), String> {
        let db_path = self.projects_dir.join(format!("{}.db", name));
        let meta_path = self.projects_dir.join(format!("{}.json", name));
        // Delete associated WAL files too
        let wal_path = self.projects_dir.join(format!("{}.db-wal", name));
        let shm_path = self.projects_dir.join(format!("{}.db-shm", name));

        std::fs::remove_file(&db_path).map_err(|e| e.to_string())?;
        std::fs::remove_file(&meta_path).ok();
        std::fs::remove_file(&wal_path).ok();
        std::fs::remove_file(&shm_path).ok();
        Ok(())
    }

    pub fn get_project_db_path(&self, name: &str) -> PathBuf {
        self.projects_dir.join(format!("{}.db", name))
    }

    pub fn set_active(&mut self, name: &str) {
        self.active_project = Some(name.to_string());
    }
}
