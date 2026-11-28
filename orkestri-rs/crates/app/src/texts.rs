// Every text of the interface, from texts.json (first written from the Electron app's ui/src/texts.js and
// ui/src/settings/texts.js, now edited here). Settings texts are under `settings.`. Language: 'en' English, anything else Portuguese.
use serde_json::Value;
use std::sync::OnceLock;

fn all() -> &'static Value {
    static TEXTS: OnceLock<Value> = OnceLock::new();
    TEXTS.get_or_init(|| {
        let mut all: Value = serde_json::from_str(include_str!("texts.json")).expect("texts.json");
        // own-texts.json: texts of the app's own settings (not in the JS), kept apart from the generated file.
        let own: Value = serde_json::from_str(include_str!("own-texts.json")).expect("own-texts.json");
        for (lang, texts) in own.as_object().unwrap() {
            for (key, text) in texts.as_object().unwrap() {
                all[lang][key] = text.clone();
            }
        }
        all
    })
}

#[derive(Clone, Copy, Default)]
pub struct Texts {
    pub english: bool,
}

impl Texts {
    pub fn get(self, key: &str) -> &'static str {
        let text = all()[if self.english { "en" } else { "pt" }][key].as_str();
        debug_assert!(text.is_some(), "no text {key}");
        text.unwrap_or("")
    }

    /// A text that is a function of its arguments in the JS. Templates of plain `${arg}` substitutions are filled
    /// here, in the order the function names its parameters; the others are ported in `call`.
    pub fn call(self, key: &str, args: &[&str]) -> String {
        let source = self.get(key).strip_prefix("fn:").unwrap_or_default();
        let (params, body) = source.split_once("=>").unwrap_or_default();
        let params: Vec<&str> = params.trim().trim_matches(|c| c == '(' || c == ')').split(',').map(str::trim).collect();
        let body = body.trim();
        // Own (BUGS #88): one pass over the template, so an argument holding `${` itself (an error's text, npm's
        // output) is put in as it is; only a placeholder that names no parameter needs a hand port.
        if let Some(template) = body.strip_prefix('`').and_then(|b| b.strip_suffix('`')) {
            let (mut out, mut rest) = (String::new(), template);
            let filled = loop {
                let Some(at) = rest.find("${") else { break true };
                let Some(end) = rest[at..].find('}').map(|e| at + e) else { break false };
                let Some(i) = params.iter().position(|p| *p == &rest[at + 2..end]) else { break false };
                out += &rest[..at];
                out += args.get(i).copied().unwrap_or_default();
                rest = &rest[end + 1..];
            };
            if filled {
                return out + rest;
            }
        }
        match key {
            // settings/texts.js: a function that answers a fixed text (`() => '...'`).
            _ if body.starts_with('\'') => return body.trim_matches('\'').to_owned(),
            // settings/texts.js: members of the one argument (`${reply.version}`), given in the order they appear.
            "settings.updates.status.updateFound" | "settings.updates.status.downloading" | "settings.updates.status.staged" | "settings.updates.status.failed"
            | "settings.updates.download.downloading" | "settings.updates.download.staged" => {
                let template = body.trim_matches('`');
                let mut out = String::new();
                let mut rest = template;
                let mut args = args.iter();
                while let Some(at) = rest.find("${") {
                    out += &rest[..at];
                    rest = &rest[at..][rest[at..].find('}').map_or(rest.len() - at, |end| end + 1)..];
                    out += args.next().copied().unwrap_or_default();
                }
                return out + rest;
            }
            "settings.data.files" => {
                let count = args.first().copied().unwrap_or_default();
                let word = match (self.english, count == "1") { (true, true) => "file", (true, false) => "files", (false, true) => "arquivo", (false, false) => "arquivos" };
                return format!("{count} {word}");
            }
            _ => {}
        }
        panic!("text {key} needs a hand port: {source}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plain_and_template() {
        let pt = Texts { english: false };
        assert_eq!(pt.get("filter"), "Filtrar");
        assert!(pt.call("deleteWorkspaceBody", &["X"]).starts_with("\"X\" e tudo"));
        assert_eq!(Texts { english: true }.get("settings.tabs.general"), "General");
        assert_eq!(pt.get("settings.general.hardwareAcceleration"), "Aceleração por hardware");
        // BUGS #88: an argument may hold `${` (npm's output in a failed preparation); it is put in as it is.
        assert_eq!(pt.call("apps.prepareFailed", &["n8n", "npm ERR! ${why} ${name}"]), "Não foi possível preparar n8n: npm ERR! ${why} ${name}");
        assert_eq!(Texts { english: true }.call("apps.downloading", &["Zed (1 / 2)", "12", "64"]), "Downloading Zed (1 / 2)… 12 / 64 MB");
    }
}
