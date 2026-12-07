mod routes;
#[cfg(test)]
mod tests;

use openidea_plugin::language_features::{Document, GutterAction, LanguageFeatures};
use openidea_plugin::{Error, Invocation, PickItem, Plugin, host, register_plugin, text::offset};

#[derive(Default)]
pub struct SpringRouteCopy;

impl LanguageFeatures for SpringRouteCopy {
    fn gutter_actions(&mut self, doc: &Document) -> Vec<GutterAction> {
        routes::markers(&doc.text)
            .into_iter()
            .map(|(line, byte)| GutterAction {
                line,
                icon: Some("copy".into()),
                tooltip: "复制接口路径 / Copy Spring Route".into(),
                command: "copy-route".into(),
                argument: Some(format!("{}:{byte}", doc.version)),
            })
            .collect()
    }
}

impl Plugin for SpringRouteCopy {
    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        argument: Option<&str>,
    ) -> Result<Option<String>, Error> {
        if id != "copy-route" {
            return Err(Error::NotFound(id.into()));
        }
        let editor = ctx.editor().ok_or("Open a Java controller first.")?;
        let document = editor.document()?;
        let caret = if let Some(target) = argument {
            let (version, byte) = target.split_once(':').ok_or("Invalid route marker.")?;
            if version.parse::<u64>().ok() != Some(document.version) {
                return Err("The document changed. Click the refreshed route icon.".into());
            }
            byte.parse::<usize>()
                .map_err(|_| "Invalid route marker offset.")?
        } else {
            let selections = editor.selections()?;
            let primary = selections
                .first()
                .ok_or("Place the caret in a mapped method.")?;
            offset(&document.text, primary.start).ok_or("The caret is outside the document.")?
        };
        let routes = routes::at(&document.text, caret)?;
        let choice = match routes.as_slice() {
            [one] => Some(one.clone()),
            many => {
                let items: Vec<_> = many.iter().map(|p| PickItem::new(p, p)).collect();
                host::pick("Choose the Spring route to copy", &items)?
            }
        };
        if let Some(path) = choice {
            host::copy_to_clipboard(&path)?;
        }
        Ok(None)
    }
}

register_plugin!(SpringRouteCopy, language_features);
