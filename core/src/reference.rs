use crate::store::Store;
use anyhow::Result;
use sag_protocol::reference::Action;

pub fn dispatch(store: &Store, action: Action) -> Result<serde_json::Value> {
    match action {
        Action::List => Ok(serde_json::to_value(store.references()?)?),
        Action::Save { reference } => Ok(serde_json::to_value(store.save_reference(&reference)?)?),
        Action::Delete { id } => {
            store.delete_reference(&id)?;
            Ok(serde_json::Value::Null)
        }
        Action::ImportBibtex { text } => Ok(serde_json::to_value(store.import_bibtex(&text)?)?),
    }
}
