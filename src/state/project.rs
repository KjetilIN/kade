use super::Persistent;
use crate::db::types::ConnectionInfo;
use crate::db::types::DatabaseDriverType;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectState {
    id: String,
    name: String,
    description: String,

    driver_type: DatabaseDriverType,
    connection_info: ConnectionInfo,
}

impl ProjectState {
    pub fn new(
        id: String,
        name: String,
        description: String,
        driver_type: DatabaseDriverType,
        connection_info: ConnectionInfo,
    ) -> Self {
        Self {
            id,
            name,
            description,
            driver_type,
            connection_info,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectStateManager {
    id_to_state: std::collections::HashMap<String, ProjectState>,
}

impl ProjectStateManager {
    pub fn new() -> Self {
        Self {
            id_to_state: std::collections::HashMap::new(),
        }
    }
    pub fn add_project(&mut self, project: ProjectState) {
        self.id_to_state.insert(project.id.clone(), project);
    }
    pub fn get_project(&self, id: &str) -> Option<&ProjectState> {
        self.id_to_state.get(id)
    }
    pub fn remove_project(&mut self, id: &str) {
        self.id_to_state.remove(id);
    }
    pub fn update_project(&mut self, id: &str, project: ProjectState) {
        self.id_to_state.insert(id.to_string(), project);
    }
    pub fn list_projects(&self) -> &std::collections::HashMap<String, ProjectState> {
        &self.id_to_state
    }
}

impl Persistent for ProjectStateManager {
    fn filename() -> &'static str {
        "projects.json"
    }
}
