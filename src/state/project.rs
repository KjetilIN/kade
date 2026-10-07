use super::Persistent;
use crate::db::driver::SqlDriver;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectState {
    id: String,
    name: String,
    description: String,
    driver: SqlDriver,
}

impl ProjectState {
    pub fn new(id: String, name: String, description: String, driver: SqlDriver) -> Self {
        Self {
            id,
            name,
            description,
            driver,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_connected(&self) -> bool {
        self.driver.is_connected()
    }

    pub fn database_name(&self) -> &str {
        self.driver.database_name()
    }

    pub async fn connect(&mut self) -> Result<(), sqlx::Error> {
        self.driver.connect().await
    }

    pub async fn query(
        &mut self,
        statement: &str,
    ) -> Result<Vec<sqlx::postgres::PgRow>, sqlx::Error> {
        self.driver.query(statement).await
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectStateManager {
    id_to_state: std::collections::HashMap<String, ProjectState>,
}

impl ProjectStateManager {
    #[allow(dead_code)]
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
    #[allow(dead_code)]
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
