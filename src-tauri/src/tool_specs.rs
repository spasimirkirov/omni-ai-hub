//! Where tools (MCP servers) come from: our own short list, a pasted `mcp.json`, a bundle file
//! (.mcpb), or the official registry. All of them become a `ToolServer`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{host_kind, slugify, HostKind, ToolServer};

/// Something the user has to fill in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Field {
    pub name: String,
    pub label: String,
    pub secret: bool,
    pub folder: bool,
    /// Several, one on each line.
    pub many: bool,
    /// "true" or nothing.
    pub switch: bool,
    pub optional: bool,
}

/// A server that can be installed, with what to know before that.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Offer {
    pub id: String,
    pub name: String,
    pub about: String,
    pub by: String,
    pub link: String,
    pub license: String,
    pub note: String,
    pub steps: Vec<String>,
    pub fields: Vec<Field>,
    pub scopes: Vec<String>,
    pub program: String,
    pub args: Vec<String>,
    pub url: String,
    pub settings: BTreeMap<String, String>,
    /// Not on the page with what is ready to install: offered when a model or a program needs it.
    pub on_request: bool,
}

impl Offer {
    /// The Hub can install it. The others a person has to fetch: their `steps` say how.
    pub fn installs(&self) -> bool {
        !(self.program.is_empty() && self.url.is_empty())
    }
}

pub fn ready() -> &'static [Offer] {
    static READY: std::sync::OnceLock<Vec<Offer>> = std::sync::OnceLock::new();
    READY.get_or_init(|| serde_json::from_str(include_str!("../tools.json")).expect("tools.json"))
}

/// Every disk of this computer.
fn disks() -> Vec<String> {
    if cfg!(windows) { ('A'..='Z').map(|l| format!("{l}:\\")).filter(|d| Path::new(d).is_dir()).collect() } else { vec!["/".into()] }
}

/// Puts what the user filled in where it belongs; new secrets come back apart. Nothing has to be
/// filled in to install it: see `missing`. `kept` are the secrets it has already, and `own` is the
/// folder of a tool that was given none.
pub fn filled(offer: &Offer, values: &BTreeMap<String, String>, kept: &[String], own: &Path) -> Result<(ToolServer, Vec<(String, String)>), String> {
    let mut server = ToolServer {
        name: offer.name.clone(), on: true, ready: offer.id.clone(), program: offer.program.clone(), args: offer.args.clone(), url: offer.url.clone(),
        settings: offer.settings.clone(), offer: (!offer.fields.is_empty()).then(|| Box::new(offer.clone())), ..Default::default()
    };
    let mut secrets = Vec::new();
    let full = offer.fields.iter().any(|f| f.switch && f.name == "full") && values.get("full").is_some_and(|v| v == "true");
    for field in &offer.fields {
        let value = values.get(&field.name).map(|v| v.trim()).unwrap_or("");
        let lines: Vec<&str> = if field.many { value.lines().map(str::trim).filter(|l| !l.is_empty()).collect() } else { vec![value] };
        for folder in lines.iter().filter(|l| field.folder && !l.is_empty()) {
            if !(Path::new(folder).is_absolute() && Path::new(folder).is_dir()) {
                return Err(format!("There is no folder {folder}. Write it in full."));
            }
        }
        if !value.is_empty() && !field.secret {
            server.values.insert(field.name.clone(), lines.join("\n"));
        }
        let place = format!("{{{}}}", field.name);
        if field.many {
            let all = if full { disks() } else if lines.is_empty() { vec![own.to_string_lossy().into_owned()] } else { lines.iter().map(|l| l.to_string()).collect() };
            server.args = server.args.into_iter().flat_map(|a| if a == place { all.clone() } else { vec![a] }).collect();
        } else if field.secret {
            // In a command its place stays: the value comes from the key store at the start.
            if !value.is_empty() {
                secrets.push((field.name.clone(), value.to_string()));
            } else if !kept.contains(&field.name) {
                if field.optional {
                    server.args.retain(|a| !a.contains(&place));
                }
                continue;
            }
            server.secrets.push(field.name.clone());
        } else if value.is_empty() {
            if field.optional {
                server.args.retain(|a| !a.contains(&place));
            }
        } else if server.args.iter().any(|a| a.contains(&place)) {
            server.args.iter_mut().for_each(|a| *a = a.replace(&place, value));
        } else if !field.switch {
            server.settings.insert(field.name.clone(), value.into());
        }
    }
    check(&server)?;
    Ok((server, secrets))
}

/// What the user still has to fill in before it can start.
pub fn missing(server: &ToolServer) -> Vec<String> {
    let there = |name: &String| server.values.contains_key(name) || server.secrets.contains(name);
    server.offer.iter().flat_map(|o| &o.fields).filter(|f| !f.optional && !there(&f.name)).map(|f| f.label.clone()).collect()
}

/// The same thing, installed before.
pub fn same(a: &ToolServer, b: &ToolServer) -> bool {
    (!a.ready.is_empty() && a.ready == b.ready) || (a.program == b.program && a.url == b.url && a.args == b.args)
}

/// What may not be saved at all.
pub fn check(server: &ToolServer) -> Result<(), String> {
    if server.name.trim().is_empty() {
        return Err("Give it a name".into());
    }
    if server.program.is_empty() == server.url.is_empty() {
        return Err("Give either a command or an address".into());
    }
    if [&server.program, &server.url].into_iter().chain(&server.args).any(|t| t.chars().any(|c| c.is_control())) {
        return Err("A command cannot have line breaks".into());
    }
    if !server.url.is_empty() {
        let url = url::Url::parse(&server.url).map_err(|_| "The address is not valid. It begins with https://")?;
        let safe = url.scheme() == "https" || (url.scheme() == "http" && host_kind(&url) != HostKind::Public);
        if !safe || url.host().is_none() || !url.username().is_empty() || url.password().is_some() {
            return Err("The address must begin with https://. Only one on this computer or in your home network may begin with http://".into());
        }
    } else if ["cmd", "powershell", "pwsh", "sh", "bash"].contains(&program_name(&server.program).as_str()) {
        // What a shell would run cannot be shown honestly.
        return Err("Give the program itself, not a shell that starts it".into());
    }
    Ok(())
}

/// Stands for the folder with the scripts of the Hub itself.
pub const OURS: &str = "{hub}/";

fn program_name(program: &str) -> String {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program).to_lowercase();
    [".exe", ".cmd", ".bat"].iter().find_map(|end| name.strip_suffix(end)).unwrap_or(&name).to_string()
}

/// Which of the Hub's own copies runs it, if any.
pub fn runtime(program: &str) -> Option<&'static str> {
    match program_name(program).as_str() {
        _ if program.contains(['/', '\\']) => None,
        "uv" | "uvx" => Some("uv"),
        "node" | "npx" => Some("node"),
        _ => None,
    }
}

/// Exactly what runs, for a person to read.
pub fn command_line(server: &ToolServer) -> String {
    if !server.url.is_empty() {
        return server.url.clone();
    }
    let quoted = |t: &String| if let Some(ours) = t.strip_prefix(OURS) { ours.to_string() } else if t.is_empty() || t.contains([' ', '"', '\'']) { format!("\"{}\"", t.replace('"', "\\\"")) } else { t.clone() };
    std::iter::once(&server.program).chain(&server.args).map(quoted).collect::<Vec<_>>().join(" ")
}

/// The arguments for our `uv` or `npx` that only fetch what a server needs, so that the first start
/// is quick and shows an honest "Downloading".
pub fn fetch_only(server: &ToolServer) -> Option<Vec<String>> {
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let args = &server.args;
    match program_name(&server.program).as_str() {
        // A script of our own: only Python has to come.
        "uv" if args.last().is_some_and(|a| a.starts_with(OURS)) => Some([&args[..args.len() - 1], &words(&["-c", ""])].concat()),
        "uvx" => {
            // Options come first; those with a value take the next word too.
            let mut at = 0;
            while at < args.len() && args[at].starts_with('-') {
                at += if args[at].contains('=') || ["-q", "--quiet", "--isolated", "--no-cache"].contains(&args[at].as_str()) { 1 } else { 2 };
            }
            let options = args.get(..at)?;
            let mut out = words(&["tool", "run"]);
            out.extend_from_slice(options);
            if !options.iter().any(|o| o == "--from" || o.starts_with("--from=")) {
                out.extend(["--from".to_string(), args.get(at)?.clone()]);
            }
            out.extend(words(&["python", "-c", ""]));
            Some(out)
        }
        "uv" if args.first().is_some_and(|a| a == "run") => {
            let at = args.iter().position(|a| a == "--directory")?;
            Some([words(&["run", "--directory"]), vec![args.get(at + 1)?.clone()], words(&["python", "-c", ""])].concat())
        }
        "npx" => {
            let package = args.iter().position(|a| a == "--package" || a == "-p").and_then(|i| args.get(i + 1)).or_else(|| args.iter().find(|a| !a.starts_with('-')))?;
            Some([words(&["-y", "--package"]), vec![package.clone()], words(&["--", "node", "-e", "0"])].concat())
        }
        _ => None,
    }
}

/// Names of settings whose value is surely a secret.
fn is_secret(name: &str) -> bool {
    let name = name.to_lowercase();
    ["key", "token", "secret", "password", "authorization", "cookie", "credential"].iter().any(|w| name.contains(w))
}

pub type Drafts = Vec<(ToolServer, Vec<(String, String)>)>;

/// The format of Claude Desktop, Cursor and LM Studio (`mcpServers`), or of VS Code (`servers`).
pub fn from_json(text: &str) -> Result<Drafts, String> {
    let data: Value = serde_json::from_str(text).map_err(|e| format!("This is not valid JSON: {e}"))?;
    let list = data.get("mcpServers").or_else(|| data.get("servers")).unwrap_or(&data);
    let single = list.get("command").is_some_and(Value::is_string) || list.get("url").is_some_and(Value::is_string);
    let items: Vec<(String, &Value)> = match list.as_object() {
        Some(_) if single => vec![("tool".into(), list)],
        Some(map) => map.iter().map(|(k, v)| (k.clone(), v)).collect(),
        None => vec![],
    };
    let mut out = Vec::new();
    for (name, item) in items {
        let text = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let mut server = ToolServer {
            name, on: true, program: text("command"), url: text("url"),
            args: item.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(|a| a.as_str().map(String::from)).collect(),
            ..Default::default()
        };
        let mut secrets = Vec::new();
        for (key, value) in ["env", "headers"].iter().filter_map(|k| item.get(*k)?.as_object()).flatten() {
            let value = value.as_str().map(String::from).unwrap_or_else(|| value.to_string());
            if is_secret(key) {
                server.secrets.push(key.clone());
                secrets.push((key.clone(), value));
            } else {
                server.settings.insert(key.clone(), value);
            }
        }
        check(&server).map_err(|e| format!("{}: {e}", server.name))?;
        out.push((server, secrets));
    }
    if out.is_empty() { Err("There are no servers in it. It should have a part named mcpServers.".into()) } else { Ok(out) }
}

/// What a person typed or pasted: settings of another program, an address, or a command.
pub fn from_text(text: &str) -> Result<Drafts, String> {
    let text = text.trim();
    if text.starts_with('{') {
        return from_json(text);
    }
    let mut server = ToolServer { on: true, ..Default::default() };
    if text.starts_with("http://") || text.starts_with("https://") {
        server.url = text.into();
        server.name = url::Url::parse(text).ok().and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").trim_start_matches("mcp.").to_string())).unwrap_or_default();
    } else {
        let mut words = words(text)?.into_iter();
        server.program = words.next().ok_or("Write an address, a command, or paste the settings")?;
        server.args = words.collect();
        // "npx -y @a/files@1 C:\\x" is called "files".
        let named = server.args.iter().find(|a| !a.starts_with('-')).filter(|_| runtime(&server.program).is_some()).unwrap_or(&server.program);
        let last = named.trim_end_matches(".exe").rsplit(['/', '\\']).next().unwrap_or("");
        server.name = last.split(['@', '=']).next().unwrap_or("").to_string();
    }
    if server.name.is_empty() {
        server.name = "tool".into();
    }
    check(&server)?;
    Ok(vec![(server, vec![])])
}

/// The words of a command. A backslash is part of a Windows path, so only quotes join words.
fn words(text: &str) -> Result<Vec<String>, String> {
    let (mut out, mut word, mut quote) = (Vec::new(), None::<String>, None);
    for c in text.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => out.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    if quote.is_some() {
        return Err("A quote is not closed".into());
    }
    out.extend(word);
    Ok(out)
}

/// What a bundle file (.mcpb) says about itself. `dir` is where it was unpacked.
pub fn from_bundle(manifest: &str, dir: &Path) -> Result<Offer, String> {
    let data: Value = serde_json::from_str(manifest).map_err(|e| format!("Its manifest.json could not be read: {e}"))?;
    let text = |path: &str| data.pointer(path).and_then(Value::as_str).unwrap_or("").to_string();
    let platform = if cfg!(windows) { "win32" } else if cfg!(target_os = "macos") { "darwin" } else { "linux" };
    let here = data.pointer("/compatibility/platforms").and_then(Value::as_array);
    if here.is_some_and(|p| !p.is_empty() && !p.iter().any(|x| x == platform)) {
        return Err("This file is for another system".into());
    }
    let mut config = data.pointer("/server/mcp_config").cloned().unwrap_or_default();
    if let Some(own) = config.pointer(&format!("/platform_overrides/{platform}")).and_then(Value::as_object).cloned() {
        for (key, value) in own {
            config[key] = value;
        }
    }
    let folder = dir.to_string_lossy().to_string();
    // ${user_config.x} becomes {x}, which is filled in like ours.
    let place = |t: &str| {
        let t = t.replace("${__dirname}", &folder).replace("${/}", std::path::MAIN_SEPARATOR_STR).replace("${pathSeparator}", std::path::MAIN_SEPARATOR_STR);
        regex::Regex::new(r"\$\{user_config\.([A-Za-z0-9_-]+)\}").unwrap().replace_all(&t, "{$1}").into_owned()
    };
    let mut args: Vec<String> = config["args"].as_array().into_iter().flatten().filter_map(Value::as_str).map(place).collect();
    let mut program = place(config["command"].as_str().unwrap_or(""));
    if text("/server/type") == "uv" {
        let entry = text("/server/entry_point");
        if program.is_empty() {
            (program, args) = ("uv".into(), vec!["run".into(), entry]);
        }
        // It is meant to run inside its own folder.
        if program == "uv" && args.first().is_some_and(|a| a == "run") && !args.iter().any(|a| a == "--directory") {
            args.splice(1..1, ["--directory".into(), folder.clone()]);
        }
    }
    if program == "python" || program == "python3" {
        // Its packages lie beside it; only a Python is missing.
        args.splice(0..0, ["run", "--no-project", "python"].map(String::from));
        program = "uv".into();
    }
    let mut fields = Vec::new();
    for (name, field) in data["user_config"].as_object().into_iter().flatten() {
        let label = field["title"].as_str().unwrap_or(name).to_string();
        let required = field["required"].as_bool().unwrap_or(false);
        fields.push(Field { name: name.clone(), label, secret: field["sensitive"] == true, folder: field["type"] == "directory", optional: !required, ..Default::default() });
    }
    // An environment value that is only a field takes the field's place, so a secret stays one.
    let mut settings = BTreeMap::new();
    for (key, value) in config["env"].as_object().into_iter().flatten() {
        let value = place(value.as_str().unwrap_or(""));
        match fields.iter_mut().find(|f| value == format!("{{{}}}", f.name)) {
            Some(field) if !args.iter().any(|a| a.contains(&value)) => field.name = key.clone(),
            _ => drop(settings.insert(key.clone(), value)),
        }
    }
    let name = [text("/display_name"), text("/name")].into_iter().find(|n| !n.is_empty()).ok_or("Its manifest.json has no name")?;
    if program.is_empty() {
        return Err("Its manifest.json does not say what to run".into());
    }
    Ok(Offer {
        id: String::new(), about: text("/description"), by: text("/author/name"), link: text("/homepage"), license: text("/license"), name, program, args, settings, fields,
        ..Default::default()
    })
}

/// One line of the registry's answer; None when it cannot run here.
pub fn from_registry(entry: &Value) -> Option<Offer> {
    let server = entry.get("server").unwrap_or(entry);
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let full = text(server, "name");
    let title = text(server, "title");
    let mut offer = Offer {
        id: full.clone(), name: if title.is_empty() { full.rsplit('/').next()?.to_string() } else { title }, about: text(server, "description"),
        by: full.split('/').next()?.to_string(), link: text(server.get("repository").unwrap_or(&Value::Null), "url"), ..Default::default()
    };
    let field = |v: &Value| Field {
        name: text(v, "name"), label: text(v, "name"), secret: v["isSecret"] == true || is_secret(&text(v, "name")), optional: v["isRequired"] != true, ..Default::default()
    };
    let remote = server["remotes"].as_array().into_iter().flatten().find(|r| r["type"] == "streamable-http" && !text(r, "url").contains('{'));
    if let Some(remote) = remote {
        offer.url = text(remote, "url");
        offer.fields = remote["headers"].as_array().into_iter().flatten().map(field).collect();
        return url::Url::parse(&offer.url).ok().filter(|u| u.scheme() == "https").map(|_| offer);
    }
    let package = server["packages"].as_array()?.iter().find(|p| {
        // One that needs arguments of its own is better added by hand.
        p.pointer("/transport/type").is_some_and(|t| t == "stdio") && ["npm", "pypi"].contains(&text(p, "registryType").as_str())
            && p["packageArguments"].as_array().is_none_or(|a| a.iter().all(|x| x["isRequired"] != true))
    })?;
    let (name, version) = (text(package, "identifier"), text(package, "version"));
    let plain = |t: &str| !t.is_empty() && !t.starts_with('-') && t.chars().all(|c| c.is_ascii_alphanumeric() || "@/._+-".contains(c));
    if !plain(&name) || !plain(&version) {
        return None;
    }
    (offer.program, offer.args) = if text(package, "registryType") == "npm" {
        ("npx".into(), vec!["-y".into(), format!("{name}@{version}")])
    } else {
        ("uvx".into(), vec!["--from".into(), format!("{name}=={version}"), name])
    };
    offer.fields = package["environmentVariables"].as_array().into_iter().flatten().map(field).collect();
    Some(offer)
}

/// The name a model calls it by: letters, digits, _ and -, at most 64.
pub fn call_name(server: &str, tool: &str) -> String {
    let clean = |t: &str| t.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect::<String>();
    let full = format!("{}__{}", clean(server), clean(tool));
    if full.len() <= 64 {
        return full;
    }
    // Two long names must not become one.
    let mark = &crate::config::sha256_hex(&full)[..8];
    format!("{}_{mark}", &full[..55])
}

pub fn free_id(name: &str, taken: &[ToolServer]) -> String {
    let id = slugify(name);
    let is_free = |id: &str| !taken.iter().any(|s| s.id == id);
    if is_free(&id) {
        return id;
    }
    (2..).map(|n| format!("{id}-{n}")).find(|id| is_free(id)).expect("numbers do not end")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn values(list: &[(&str, &str)]) -> BTreeMap<String, String> {
        list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }
    fn offer(id: &str) -> &'static Offer {
        ready().iter().find(|o| o.id == id).unwrap()
    }

    #[test]
    fn everything_in_our_list_can_be_installed_and_is_one_exact_version() {
        let here = std::env::temp_dir().to_string_lossy().to_string();
        let exact = regex::Regex::new(r"(==|@)\d+\.\d+\.\d+$").unwrap();
        for offer in ready().iter().filter(|o| o.installs()) {
            let all = offer.fields.iter().map(|f| (f.name.clone(), if f.folder { here.clone() } else { "x".into() })).collect();
            let (server, _) = filled(offer, &all, &[], Path::new("/own")).unwrap();
            assert!(missing(&server).is_empty() && filled(offer, &BTreeMap::new(), &[], Path::new("/own")).is_ok());
            assert!(!command_line(&server).contains('{'), "{}", offer.id);
            assert!(offer.link.starts_with("https://") && !offer.about.is_empty() && !offer.by.is_empty());
            if !server.program.is_empty() {
                assert!(runtime(&server.program).is_some() && fetch_only(&server).is_some());
                let ours = server.args.last().is_some_and(|a| a.starts_with(OURS));
                assert!(ours || exact.is_match(server.args.iter().find(|a| a.contains("==") || a[1..].contains('@')).unwrap()));
            }
        }
    }

    #[test]
    fn blender_and_mail_come_only_when_they_are_needed() {
        assert_eq!(ready().iter().filter(|o| !o.on_request).map(|o| o.id.as_str()).collect::<Vec<_>>(), ["web-search", "comfyui", "calendar", "news", "files", "browser"]);
        assert!(offer("mail").on_request && offer("blender-lab").on_request);
        assert!(offer("mail").installs() && !offer("blender-lab").installs());
    }

    #[test]
    fn a_secret_never_lands_among_the_settings() {
        let (server, secrets) = filled(offer("mail"), &values(&[("MAIL_ADDRESS", "me"), ("MAIL_PASSWORD", " hush ")]), &[], Path::new("/own")).unwrap();
        assert_eq!((server.settings["MAIL_ADDRESS"].as_str(), server.secrets.as_slice()), ("me", ["MAIL_PASSWORD".to_string()].as_slice()));
        assert_eq!(secrets, [("MAIL_PASSWORD".to_string(), "hush".to_string())]);
        assert!(!serde_json::to_string(&server).unwrap().contains("hush"));
        // Only what is new has to be written again.
        let kept = |kept: &[String]| missing(&filled(offer("mail"), &values(&[("MAIL_ADDRESS", "you")]), kept, Path::new("/own")).unwrap().0);
        assert_eq!((kept(&[]), kept(&server.secrets)), (vec!["App password".to_string()], vec![]));
    }

    #[test]
    fn files_begin_with_their_own_folder_and_get_more_in_the_settings() {
        let args = |list: &[(&str, &str)]| filled(offer("files"), &values(list), &[], Path::new("/own")).map(|(s, _)| s.args[2..].to_vec());
        assert_eq!(args(&[]).unwrap(), ["/own"]);
        let here = std::env::temp_dir().to_string_lossy().to_string();
        assert_eq!(args(&[("folders", &format!("{here}\n\n {here} "))]).unwrap(), [here.clone(), here.clone()]);
        assert_eq!(args(&[("folders", &here), ("full", "true")]).unwrap(), disks());
        assert!(!disks().is_empty() && args(&[("folders", "relative")]).is_err());
    }

    #[test]
    fn one_thing_is_installed_once() {
        let mail = |id: &str| filled(offer("mail"), &values(&[("MAIL_ADDRESS", id)]), &[], Path::new("/own")).unwrap().0;
        assert!(same(&mail("a"), &mail("b")));
        let pasted = |text: &str| from_text(text).unwrap().remove(0).0;
        assert!(same(&pasted("npx -y a@1"), &pasted("npx -y a@1")) && !same(&pasted("npx -y a@1"), &pasted("npx -y b@1")));
    }

    #[test]
    fn pasted_settings_of_other_programs_are_read() {
        let list = from_json(r#"{"mcpServers": {"git": {"command": "uvx", "args": ["mcp-git"], "env": {"GIT_TOKEN": "t0", "LEVEL": "info"}}, "far": {"url": "https://a.b/mcp", "headers": {"Authorization": "Bearer q"}}}}"#).unwrap();
        assert_eq!((list[0].0.settings["LEVEL"].as_str(), list[0].0.secrets[0].as_str(), list[0].1[0].1.as_str()), ("info", "GIT_TOKEN", "t0"));
        assert_eq!((list[1].0.url.as_str(), list[1].1[0].1.as_str()), ("https://a.b/mcp", "Bearer q"));
        assert_eq!(from_json(r#"{"servers": {"x": {"type": "http", "url": "http://127.0.0.1:8000/mcp"}}}"#).unwrap().len(), 1);
        assert_eq!(from_json(r#"{"command": "npx", "args": ["-y", "p"]}"#).unwrap()[0].0.program, "npx");
        for bad in ["{", "{}", "[]", r#"{"mcpServers": {"x": {"url": "http://evil.example/mcp"}}}"#, r#"{"mcpServers": {"x": {"command": "cmd", "args": ["/c", "x"]}}}"#, r#"{"mcpServers": {"x": {"url": "https://me:pw@a.b/"}}}"#] {
            assert!(from_json(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_address_or_a_command_is_enough() {
        let one = |text: &str| from_text(text).map(|mut l| l.remove(0).0);
        let far = one(" https://mcp.exa.ai/mcp ").unwrap();
        assert_eq!((far.name.as_str(), far.url.as_str()), ("exa.ai", "https://mcp.exa.ai/mcp"));
        let files = one(r#"npx -y @a/files@1.0.0 "C:\My files""#).unwrap();
        assert_eq!((files.name.as_str(), files.program.as_str(), files.args.last().unwrap().as_str()), ("files", "npx", r"C:\My files"));
        assert_eq!(one(r"C:\tools\my-server.exe --x").unwrap().name, "my-server");
        assert_eq!(from_text(r#"{"mcpServers": {"git": {"command": "uvx", "args": ["mcp-git"]}}}"#).unwrap()[0].0.name, "git");
        for bad in ["", "npx \"open", "http://evil.example/mcp", "cmd /c x"] {
            assert!(from_text(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn what_runs_is_shown_and_can_be_fetched_first() {
        let server = |program: &str, args: &[&str]| ToolServer { program: program.into(), args: args.iter().map(|a| a.to_string()).collect(), ..Default::default() };
        assert_eq!(command_line(&server("npx", &["-y", "p", "C:\\My files"])), "npx -y p \"C:\\My files\"");
        let fetch = |program: &str, args: &[&str]| fetch_only(&server(program, args)).map(|a| a.join(" "));
        assert_eq!(fetch("uvx", &["--with", "b==1", "--from", "a==2", "a", "--x"]).unwrap(), "tool run --with b==1 --from a==2 python -c ");
        assert_eq!(fetch("uvx", &["mcp-git", "--repo", "x"]).unwrap(), "tool run --from mcp-git python -c ");
        assert_eq!(fetch("npx", &["-y", "@a/b@1", "/tmp"]).unwrap(), "-y --package @a/b@1 -- node -e 0");
        assert_eq!(fetch("my-server", &[]), None);
        assert_eq!((runtime("npx"), runtime("C:\\own\\node.exe"), runtime("uv")), (Some("node"), None, Some("uv")));
    }

    #[test]
    fn a_bundle_says_how_it_runs() {
        let dir = Path::new("/bundles/b");
        let blender = from_bundle(r#"{"name":"Blender","version":"1.0.3","server":{"type":"uv","entry_point":"blmcp/__init__.py","mcp_config":{"command":"uv","args":["run","blender-mcp"]}}}"#, dir).unwrap();
        assert_eq!((blender.program.as_str(), blender.args.join(" ").as_str()), ("uv", "run --directory /bundles/b blender-mcp"));
        let node = from_bundle(r#"{"name":"n","display_name":"Notes","server":{"type":"node","mcp_config":{"command":"node","args":["${__dirname}/s.js","${user_config.dir}"],"env":{"API":"${user_config.key}","MODE":"x"}}},
            "user_config":{"dir":{"type":"directory","title":"Folder","required":true},"key":{"type":"string","title":"Key","sensitive":true,"required":true}}}"#, dir).unwrap();
        assert_eq!(node.args, ["/bundles/b/s.js", "{dir}"]);
        let here = std::env::temp_dir().to_string_lossy().to_string();
        let (server, secrets) = filled(&node, &values(&[("dir", &here), ("API", "s3")]), &[], Path::new("/own")).unwrap();
        assert_eq!((server.args[1].as_str(), server.settings["MODE"].as_str(), secrets[0].0.as_str(), secrets[0].1.as_str()), (here.as_str(), "x", "API", "s3"));
        let python = from_bundle(r#"{"name":"p","server":{"type":"python","mcp_config":{"command":"python","args":["${__dirname}/m.py"]}}}"#, dir).unwrap();
        assert_eq!((python.program.as_str(), python.args.join(" ").as_str()), ("uv", "run --no-project python /bundles/b/m.py"));
        assert!(from_bundle(r#"{"name":"p","server":{}}"#, dir).is_err());
    }

    #[test]
    fn the_registry_gives_only_what_can_run_here() {
        let npm = json!({"server": {"name": "io.x/notes", "description": "d", "packages": [{"registryType": "npm", "identifier": "@x/notes", "version": "1.2.3", "transport": {"type": "stdio"},
            "environmentVariables": [{"name": "NOTES_TOKEN", "isRequired": true}]}]}});
        let offer = from_registry(&npm).unwrap();
        assert_eq!((offer.name.as_str(), offer.args.join(" ").as_str(), offer.fields[0].secret, offer.fields[0].optional), ("notes", "-y @x/notes@1.2.3", true, false));
        let remote = json!({"name": "a.b/c", "remotes": [{"type": "streamable-http", "url": "https://a.b/mcp"}]});
        assert_eq!(from_registry(&remote).unwrap().url, "https://a.b/mcp");
        for bad in [
            json!({"name": "a/b", "remotes": [{"type": "streamable-http", "url": "http://a.b/mcp"}]}),
            json!({"name": "a/b", "packages": [{"registryType": "oci", "identifier": "x", "version": "1", "transport": {"type": "stdio"}}]}),
            json!({"name": "a/b", "packages": [{"registryType": "npm", "identifier": "--evil", "version": "1", "transport": {"type": "stdio"}}]}),
        ] {
            assert!(from_registry(&bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn names_for_models_are_short_and_different() {
        assert_eq!(call_name("web-search", "web.find"), "web-search__web_find");
        let (a, b) = (call_name("s", &"x".repeat(80)), call_name("s", &"x".repeat(81)));
        assert!(a.len() <= 64 && a != b);
    }
}
