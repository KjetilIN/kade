mod composer;
pub use composer::{AgentLock, InputMode, InputSection, InputSubmission};

mod error_display;

mod transcript;
pub use transcript::tool_row_id;
use transcript::AgentTranscript;

mod output;
pub use output::{OutputCanvas, OutputView};

mod diagram;
pub use diagram::{MiniDiagram, SchemaDiagram};

mod schema_browser;
pub use schema_browser::SchemaBrowser;

mod confirm_unsafe_query;
pub use confirm_unsafe_query::ConfirmUnsafeQueryDialog;
