//! Workflows as ComfyUI saves them from its own window: what they make, what they lack, and how
//! they become the kind a program can send ("API format", docs.comfy.org/development/api-development/workflow-api-format).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use serde_json::{json, Map, Value};

const MAX: u64 = 20 * 1024 * 1024;

/// One that is saved in ComfyUI.
#[derive(Debug, Serialize)]
pub struct Saved {
    /// With the folder it is in: "faces/portrait".
    pub name: String,
    /// "image", "video", "audio", "3d" or "other".
    pub kind: &'static str,
    pub steps: usize,
    /// Seconds since 1970.
    pub changed: u64,
    /// Model files it names that are not on this computer.
    pub lacks: Vec<String>,
}

pub fn is_from_the_window(flow: &Value) -> bool {
    flow["nodes"].is_array() && flow["links"].is_array()
}

fn subgraphs(flow: &Value) -> impl Iterator<Item = &Value> {
    flow["definitions"]["subgraphs"].as_array().into_iter().flatten()
}

/// Every node, those inside of others too.
pub fn nodes(flow: &Value) -> Vec<&Value> {
    std::iter::once(flow).chain(subgraphs(flow)).flat_map(|f| f["nodes"].as_array().into_iter().flatten()).collect()
}

pub fn on(node: &Value) -> bool {
    // 2 = muted, 4 = passed by.
    !matches!(node["mode"].as_i64(), Some(2 | 4))
}

/// What comes out at the end, by the nodes that save or show it. For both kinds of workflow.
pub fn kind(flow: &Value) -> &'static str {
    let classes: Vec<&str> = if is_from_the_window(flow) {
        nodes(flow).into_iter().filter(|n| on(n)).filter_map(|n| n["type"].as_str()).collect()
    } else {
        flow.as_object().into_iter().flat_map(|o| o.values()).filter_map(|n| n["class_type"].as_str()).collect()
    };
    let has = |words: &[&str]| classes.iter().any(|c| words.iter().any(|w| c.contains(w)));
    match () {
        _ if has(&["SaveVideo", "VideoCombine", "SaveWEBM", "SaveAnimated", "PreviewVideo"]) => "video",
        _ if has(&["SaveGLB", "Preview3D", "Save3D"]) => "3d",
        _ if has(&["SaveAudio", "PreviewAudio"]) => "audio",
        _ if has(&["SaveImage", "PreviewImage"]) => "image",
        _ => "other",
    }
}

/// Nodes that only the window knows: notes, and wires without a line (KJNodes, rgthree). They do no work.
pub fn is_only_drawn(class: &str) -> bool {
    matches!(class, "Note" | "MarkdownNote" | "Reroute" | "PrimitiveNode" | "SetNode" | "GetNode" | "Label (rgthree)" | "Bookmark (rgthree)" | "Fast Groups Muter (rgthree)" | "Fast Groups Bypasser (rgthree)" | "Fast Muter (rgthree)" | "Fast Bypasser (rgthree)")
}

/// Has it a place for words? Without the nodes of ComfyUI at hand this is told by their names.
pub fn takes_words(flow: &Value) -> bool {
    nodes(flow).into_iter().filter(|n| on(n)).filter_map(|n| n["type"].as_str()).any(|t| t.contains("TextEncode"))
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn lacks(flow: &Value, there: &BTreeSet<String>) -> Vec<String> {
    let mut named = BTreeSet::new();
    for node in nodes(flow).into_iter().filter(|n| on(n)) {
        let values = match &node["widgets_values"] {
            Value::Array(list) => list.iter().collect::<Vec<_>>(),
            Value::Object(map) => map.values().collect(),
            _ => vec![],
        };
        named.extend(values.into_iter().filter_map(Value::as_str).filter(|v| crate::comfy_disk::is_model(Path::new(v))).map(file_name));
    }
    named.into_iter().filter(|n| !there.contains(*n)).map(String::from).collect()
}

fn read(path: &Path) -> Option<Value> {
    let size = path.metadata().ok()?.len();
    if size > MAX { None } else { serde_json::from_slice(&std::fs::read(path).ok()?).ok() }
}

/// All that are saved in this folder. `there`: the names of the model files on this computer.
pub fn saved(folder: &Path, there: &BTreeSet<String>) -> Vec<Saved> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut look = vec![(folder.to_path_buf(), 0)];
    while let Some((dir, deep)) = look.pop() {
        for path in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if path.is_dir() {
                if deep < 4 {
                    look.push((path, deep + 1));
                }
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
                files.push(path);
            }
        }
    }
    let mut found: Vec<Saved> = files.iter().filter_map(|path| {
        let flow = read(path).filter(is_from_the_window)?;
        let changed = path.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
        let name = path.strip_prefix(folder).ok()?.with_extension("").to_string_lossy().replace('\\', "/");
        Some(Saved { name, kind: kind(&flow), steps: nodes(&flow).len(), changed, lacks: lacks(&flow, there) })
    }).collect();
    found.sort_by_key(|s| std::cmp::Reverse(s.changed));
    found
}

/// Only one that `saved` lists: a name is never used as a path.
pub fn open(folder: &Path, name: &str) -> Option<Value> {
    let listed = saved(folder, &BTreeSet::new()).into_iter().find(|s| s.name == name)?;
    read(&folder.join(format!("{}.json", listed.name)))
}

/// Where a wire comes from.
enum From {
    Node(String, u64),
    Is(Value),
}

/// A workflow, or one inside of another: `prefix` keeps the ids apart, `outside` is where it is used.
struct Scope<'a> {
    prefix: String,
    nodes: BTreeMap<i64, &'a Value>,
    /// id -> (from node, its output, to node, its input)
    links: BTreeMap<i64, (i64, u64, i64, u64)>,
    inner: Option<(&'a Value, &'a Value)>,
    outside: Option<&'a Scope<'a>>,
}

/// The ids of the two edges of an inner workflow.
const INPUTS: i64 = -10;
const OUTPUTS: i64 = -20;
/// A circle of wires must end.
const LONGEST: usize = 64;

impl<'a> Scope<'a> {
    fn new(flow: &'a Value, prefix: String, inner: Option<(&'a Value, &'a Value)>, outside: Option<&'a Scope<'a>>) -> Scope<'a> {
        let number = |v: &Value| v.as_i64().or_else(|| v.as_str()?.parse().ok());
        let links = flow["links"].as_array().into_iter().flatten().filter_map(|l| {
            let part = |place: usize, name: &str| number(if l.is_array() { &l[place] } else { &l[name] });
            Some((part(0, "id")?, (part(1, "origin_id")?, part(2, "origin_slot")? as u64, part(3, "target_id")?, part(4, "target_slot")? as u64)))
        }).collect();
        let nodes = flow["nodes"].as_array().into_iter().flatten().filter_map(|n| Some((number(&n["id"])?, n))).collect();
        Scope { prefix, nodes, links, inner, outside }
    }

    fn from(&self, all: &'a Value, link: &Value, left: usize) -> Option<From> {
        let left = left.checked_sub(1)?;
        let &(origin, slot, ..) = self.links.get(&link.as_i64()?)?;
        if origin == INPUTS {
            let (used, flow) = self.inner?;
            let name = &flow["inputs"][slot as usize]["name"];
            let input = used["inputs"].as_array()?.iter().find(|i| i["name"] == *name)?;
            return match self.outside?.from(all, &input["link"], left) {
                None => shown_values(used).remove(name.as_str()?).map(From::Is),
                found => found,
            };
        }
        let node = *self.nodes.get(&origin)?;
        let class = node["type"].as_str()?;
        match node["mode"].as_i64() {
            Some(2) => return None,
            Some(4) => {
                // Passed by: what comes in of the same kind goes out.
                let kind = &node["outputs"][slot as usize]["type"];
                let through = node["inputs"].as_array()?.iter().find(|i| i["type"] == *kind && !i["link"].is_null())?;
                return self.from(all, &through["link"], left);
            }
            _ => {}
        }
        if class == "Reroute" {
            return self.from(all, &node["inputs"][0]["link"], left);
        }
        if class == "GetNode" {
            // The other end of a wire without a line has the same name.
            let name = node["widgets_values"].get(0)?;
            let set = self.nodes.values().find(|n| n["type"] == "SetNode" && n["widgets_values"].get(0) == Some(name))?;
            return self.from(all, &set["inputs"][0]["link"], left);
        }
        if class == "PrimitiveNode" {
            return node["widgets_values"].get(0).cloned().map(From::Is);
        }
        if let Some(flow) = subgraphs(all).find(|s| s["id"] == class) {
            let inside = Scope::new(flow, format!("{}{origin}:", self.prefix), Some((node, flow)), Some(self));
            let link = inside.links.iter().find(|(_, l)| l.2 == OUTPUTS && l.3 == slot).map(|(id, _)| *id)?;
            return inside.from(all, &json!(link), left);
        }
        Some(From::Node(format!("{}{origin}", self.prefix), slot))
    }

    fn write(&self, all: &'a Value, info: &Value, out: &mut Map<String, Value>, deep: usize) -> Result<(), String> {
        for (id, node) in self.nodes.iter().filter(|(_, n)| on(n)) {
            let Some(class) = node["type"].as_str() else { continue };
            if is_only_drawn(class) {
                continue;
            }
            if let Some(flow) = subgraphs(all).find(|s| s["id"] == class) {
                if deep > 8 {
                    return Err("This workflow holds itself".into());
                }
                Scope::new(flow, format!("{}{id}:", self.prefix), Some((node, flow)), Some(self)).write(all, info, out, deep + 1)?;
                continue;
            }
            let mut inputs = own_values(node, info).ok_or_else(|| format!("This workflow needs the node \"{class}\", which your ComfyUI does not have."))?;
            for input in node["inputs"].as_array().into_iter().flatten() {
                let Some(name) = input["name"].as_str() else { continue };
                match self.from(all, &input["link"], LONGEST) {
                    Some(From::Node(from, slot)) => drop(inputs.insert(name.into(), json!([from, slot]))),
                    Some(From::Is(value)) => drop(inputs.insert(name.into(), value)),
                    None => {}
                }
            }
            fill_up(&mut inputs, &info[class]["input"]);
            out.insert(format!("{}{id}", self.prefix), json!({"class_type": class, "inputs": inputs, "_meta": {"title": node["title"].as_str().unwrap_or(class)}}));
        }
        Ok(())
    }
}

/// What is written in the fields of a node: the values stand in a row without their names, and
/// `info` (the "object_info" of ComfyUI) says which fields there are. None: ComfyUI has no such node.
fn own_values(node: &Value, info: &Value) -> Option<Map<String, Value>> {
    let known = &info[node["type"].as_str()?]["input"];
    if !known.is_object() {
        return None;
    }
    if let Some(named) = node["widgets_values"].as_object() {
        return Some(named.iter().filter(|(k, _)| *k != "videopreview").map(|(k, v)| (k.clone(), v.clone())).collect());
    }
    let listed = |name: &str| node["inputs"].as_array().into_iter().flatten().find(|i| i["name"] == name).map(|i| i["widget"].is_object());
    let mut values = node["widgets_values"].as_array().into_iter().flatten().peekable();
    let mut found = Map::new();
    read_fields(known, "", &listed, &mut values, &mut found);
    Some(found)
}

type Row<'a> = std::iter::Peekable<std::iter::Flatten<std::option::IntoIter<&'a Vec<Value>>>>;

fn read_fields(known: &Value, prefix: &str, listed: &dyn Fn(&str) -> Option<bool>, values: &mut Row, found: &mut Map<String, Value>) {
    for (name, about) in ["required", "optional"].iter().flat_map(|part| known[*part].as_object().into_iter().flatten()) {
        let name = format!("{prefix}{name}");
        let (kind, more) = (&about[0], &about[1]);
        let choice = kind == "COMFY_DYNAMICCOMBO_V3";
        let field = kind.is_array() || choice || matches!(kind.as_str(), Some("INT" | "FLOAT" | "STRING" | "BOOLEAN" | "COMBO"));
        // A wire alone, or a kind of field we do not know but the workflow does.
        if !listed(&name).unwrap_or(field && more["forceInput"] != true && more["socketless"] != false) {
            continue;
        }
        let Some(value) = values.next() else { return };
        found.insert(name.clone(), value.clone());
        if value.is_number() {
            values.next_if(|v| is_after_a_seed(v));
        }
        // What is chosen here brings fields of its own.
        if let Some(chosen) = more["options"].as_array().filter(|_| choice).and_then(|o| o.iter().find(|o| o["key"] == *value)) {
            read_fields(&chosen["inputs"], &format!("{name}."), listed, values, found);
        }
    }
}

/// A field that is newer than the workflow, or was left empty, has the value ComfyUI begins with.
fn fill_up(inputs: &mut Map<String, Value>, known: &Value) {
    for (name, about) in known["required"].as_object().into_iter().flatten() {
        let begins = match &about[0] {
            Value::Array(choices) => about[1].get("default").or(choices.first()),
            _ => about[1].get("default").or(about[1]["options"].get(0).filter(|o| o.is_string())),
        };
        let right = inputs.get(name).is_some_and(|v| match about[0].as_str() {
            _ if v.is_array() => true,
            Some("INT" | "FLOAT") => v.is_number(),
            Some("BOOLEAN") => v.is_boolean(),
            _ => !v.is_null(),
        });
        if let (false, Some(value)) = (right, begins) {
            inputs.insert(name.clone(), value.clone());
        }
    }
}

/// The fields an inner workflow shows on its outside. When they do not fit their names one by one,
/// what its own nodes hold is used.
fn shown_values(used: &Value) -> Map<String, Value> {
    let field = |i: &&Value| i["widget"].is_object() || matches!(i["type"].as_str(), Some("INT" | "FLOAT" | "STRING" | "BOOLEAN" | "COMBO"));
    let names: Vec<&str> = used["inputs"].as_array().into_iter().flatten().filter(field).filter_map(|i| i["name"].as_str()).collect();
    let mut values: Vec<&Value> = Vec::new();
    for value in used["widgets_values"].as_array().into_iter().flatten() {
        if !(is_after_a_seed(value) && values.last().is_some_and(|v| v.is_number())) {
            values.push(value);
        }
    }
    if names.len() != values.len() {
        return Map::new();
    }
    names.into_iter().zip(values).filter(|(_, v)| !v.is_null()).map(|(n, v)| (n.into(), v.clone())).collect()
}

/// Beside a seed stands what happens to it afterwards; that is only for the window.
fn is_after_a_seed(value: &Value) -> bool {
    matches!(value.as_str(), Some("fixed" | "increment" | "decrement" | "randomize"))
}

/// The workflow as a program sends it. `info`: what ComfyUI says about its nodes.
pub fn for_programs(flow: &Value, info: &Value) -> Result<Value, String> {
    let mut out = Map::new();
    Scope::new(flow, String::new(), None, None).write(flow, info, &mut out, 0)?;
    if out.is_empty() { Err("This workflow is empty".into()) } else { Ok(Value::Object(out)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sampler with a rerouted model, words inside of an inner workflow, a muted and a passed by node.
    fn flow() -> Value {
        json!({"nodes": [
            {"id": 1, "type": "UNETLoader", "mode": 0, "inputs": [{"name": "unet_name", "type": "COMBO", "widget": {"name": "unet_name"}, "link": null}], "outputs": [{"type": "MODEL"}], "widgets_values": ["z\\here.safetensors"]},
            {"id": 2, "type": "Reroute", "mode": 0, "inputs": [{"name": "", "type": "*", "link": 10}]},
            {"id": 3, "type": "LoraLoaderModelOnly", "mode": 4, "inputs": [{"name": "model", "type": "MODEL", "link": 11}], "outputs": [{"type": "MODEL"}], "widgets_values": ["gone.safetensors", 1]},
            {"id": 4, "type": "KSampler", "mode": 0, "inputs": [{"name": "model", "type": "MODEL", "link": 12}, {"name": "positive", "type": "CONDITIONING", "link": 13},
                {"name": "seed", "type": "INT", "widget": {"name": "seed"}, "link": null}, {"name": "steps", "type": "INT", "widget": {"name": "steps"}, "link": 14}],
                "outputs": [{"type": "LATENT"}], "widgets_values": [7, "randomize", 20, 1.5, "by hand", 640, 0.5]},
            {"id": 5, "type": "inner-1", "mode": 0, "inputs": [{"name": "text", "type": "STRING", "widget": {"name": "text"}, "link": null}, {"name": "clip", "type": "CLIP", "link": 15}], "outputs": [{"type": "CONDITIONING"}], "widgets_values": ["a fox"]},
            {"id": 6, "type": "PrimitiveNode", "mode": 0, "outputs": [{"type": "INT"}], "widgets_values": [9, "fixed"]},
            {"id": 7, "type": "CLIPLoader", "mode": 0, "inputs": [{"name": "clip_name", "type": "COMBO", "widget": {"name": "clip_name"}, "link": null}], "outputs": [{"type": "CLIP"}], "widgets_values": ["words.safetensors"]},
            {"id": 8, "type": "SaveImage", "mode": 0, "inputs": [{"name": "images", "type": "IMAGE", "link": null}, {"name": "filename_prefix", "type": "STRING", "widget": {"name": "filename_prefix"}, "link": null}], "widgets_values": ["x"]},
            {"id": 9, "type": "SaveVideo", "mode": 2, "inputs": []}, {"id": 11, "type": "MarkdownNote", "mode": 0, "widgets_values": ["read me"]}],
          "links": [[10, 1, 0, 2, 0, "MODEL"], [11, 2, 0, 3, 0, "MODEL"], [12, 3, 0, 4, 0, "MODEL"], [13, 5, 0, 4, 1, "CONDITIONING"], [14, 6, 0, 4, 3, "INT"], [15, 7, 0, 5, 1, "CLIP"]],
          "definitions": {"subgraphs": [{"id": "inner-1", "inputs": [{"name": "text"}, {"name": "clip"}], "outputs": [{"name": "out"}],
            "nodes": [{"id": 1, "type": "CLIPTextEncode", "mode": 0, "inputs": [{"name": "clip", "type": "CLIP", "link": 2}, {"name": "text", "type": "STRING", "widget": {"name": "text"}, "link": 1}], "outputs": [{"type": "CONDITIONING"}], "widgets_values": ["old words"]}],
            "links": [{"id": 1, "origin_id": -10, "origin_slot": 0, "target_id": 1, "target_slot": 1}, {"id": 2, "origin_id": -10, "origin_slot": 1, "target_id": 1, "target_slot": 0}, {"id": 3, "origin_id": 1, "origin_slot": 0, "target_id": -20, "target_slot": 0}]}]}})
    }

    #[test]
    fn a_saved_workflow_becomes_one_for_programs() {
        let info = json!({
            "UNETLoader": {"input": {"required": {"unet_name": [["a"], {}], "weight_dtype": ["COMBO", {}]}}}, "CLIPLoader": {"input": {"required": {"clip_name": [["a"], {}]}}},
            "KSampler": {"input": {"required": {"model": ["MODEL", {}], "seed": ["INT", {}], "steps": ["INT", {}], "cfg": ["FLOAT", {}], "size": ["COMFY_DYNAMICCOMBO_V3", {"options": [{"key": "by hand", "inputs": {"required": {"width": ["INT", {}]}}}]}], "positive": ["CONDITIONING", {}]}, "optional": {"denoise": ["FLOAT", {}]}}},
            "CLIPTextEncode": {"input": {"required": {"text": ["STRING", {}], "clip": ["CLIP", {}]}}}, "SaveImage": {"input": {"required": {"images": ["IMAGE", {}], "filename_prefix": ["STRING", {}]}}}});
        let made = for_programs(&flow(), &info).unwrap();
        let inputs = |id: &str| made[id]["inputs"].clone();
        assert_eq!(made.as_object().unwrap().keys().collect::<Vec<_>>(), ["1", "4", "5:1", "7", "8"]);
        assert_eq!(inputs("4"), json!({"model": ["1", 0], "positive": ["5:1", 0], "seed": 7, "steps": 9, "cfg": 1.5, "size": "by hand", "size.width": 640, "denoise": 0.5}));
        assert_eq!(inputs("5:1"), json!({"clip": ["7", 0], "text": "a fox"}));
        assert_eq!(kind(&made), "image");
        let other = json!({"nodes": [{"id": 1, "type": "Nobody's", "inputs": [], "widgets_values": [1]}], "links": []});
        assert!(for_programs(&other, &info).unwrap_err().contains("Nobody's"));
    }

    #[test]
    fn what_is_saved_says_what_it_makes_and_lacks() {
        let dir = std::env::temp_dir().join(format!("hub-flows-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("faces")).unwrap();
        std::fs::write(dir.join("faces/one.json"), flow().to_string()).unwrap();
        std::fs::write(dir.join("for programs.json"), r#"{"1":{"class_type":"SaveImage","inputs":{}}}"#).unwrap();
        std::fs::write(dir.join("broken.json"), "{").unwrap();
        let found = saved(&dir, &["here.safetensors".to_string()].into());
        let opened = (open(&dir, "faces/one"), open(&dir, "../faces/one"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].name.as_str(), found[0].kind, found[0].steps, found[0].lacks.clone()), ("faces/one", "image", 11, vec!["words.safetensors".to_string()]));
        assert!(opened.0.is_some() && opened.1.is_none());
    }

    #[test]
    fn a_wire_without_a_line_goes_to_where_its_name_begins() {
        let flow = json!({"nodes": [{"id": 1, "type": "Loader", "outputs": [{"type": "MODEL"}]}, {"id": 2, "type": "SetNode", "inputs": [{"name": "MODEL", "type": "MODEL", "link": 5}], "widgets_values": ["wan"]},
            {"id": 3, "type": "GetNode", "outputs": [{"type": "MODEL"}], "widgets_values": ["wan"]}, {"id": 4, "type": "Sampler", "inputs": [{"name": "model", "type": "MODEL", "link": 6}]}], "links": [[5, 1, 0, 2, 0, "MODEL"], [6, 3, 0, 4, 0, "MODEL"]]});
        let made = for_programs(&flow, &json!({"Loader": {"input": {}}, "Sampler": {"input": {"required": {"model": ["MODEL"]}}}})).unwrap();
        assert_eq!((made.as_object().unwrap().len(), &made["4"]["inputs"]["model"]), (2, &json!(["1", 0])));
    }

    /// By hand, with a folder of ready workflows: COMFY_FLOWS=... COMFY_INFO=object_info.json cargo test ready_ones -- --ignored --nocapture
    #[test]
    #[ignore]
    fn ready_ones_can_be_taken() {
        let folder = std::env::var("COMFY_FLOWS").unwrap();
        let info: Value = serde_json::from_slice(&std::fs::read(std::env::var("COMFY_INFO").unwrap()).unwrap()).unwrap();
        // A field that must be there and is not: the values were read in a wrong order.
        let bare = |made: &Value| made.as_object().unwrap().values().find_map(|n| {
            let class = n["class_type"].as_str().unwrap();
            let must = info[class]["input"]["required"].as_object()?;
            let name = must.iter().find(|(k, about)| n["inputs"].get(*k).is_none() && !about[0].as_str().is_some_and(|t| t.starts_with("COMFY_AUTOGROW")))?.0;
            Some(format!("{class} has no {name}"))
        });
        let odd = |made: &Value| made.as_object().unwrap().values().find_map(|n| {
            let class = n["class_type"].as_str().unwrap();
            n["inputs"].as_object().unwrap().iter().find_map(|(k, v)| {
                let about = ["required", "optional"].iter().find_map(|p| info[class]["input"][*p].get(k))?;
                let right = match about[0].as_str() { Some("INT" | "FLOAT") => v.is_number(), Some("STRING") => v.is_string(), Some("BOOLEAN") => v.is_boolean(), _ => true };
                (!right && !v.is_array()).then(|| format!("{class} {k} is odd"))
            })
        });
        let (mut good, mut bad, mut kinds) = (0, BTreeMap::<String, Vec<String>>::new(), BTreeMap::<&str, usize>::new());
        for path in std::fs::read_dir(folder).unwrap().flatten().map(|e| e.path()) {
            let Some(flow) = read(&path).filter(is_from_the_window) else { continue };
            *kinds.entry(kind(&flow)).or_default() += 1;
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let lost = |made: &Value| made.as_object().unwrap().values().flat_map(|n| n["inputs"].as_object().unwrap().values())
                .any(|v| v.as_array().is_some_and(|l| l.len() == 2 && l[0].is_string() && l[1].is_u64() && made.get(l[0].as_str().unwrap()).is_none()));
            match for_programs(&flow, &info) {
                Ok(made) if bare(&made).is_some() => bad.entry(bare(&made).unwrap()).or_default().push(name),
                Ok(made) if odd(&made).is_some() => bad.entry(odd(&made).unwrap()).or_default().push(name),
                Ok(made) if !lost(&made) => good += 1,
                Ok(_) => bad.entry("a wire to nowhere".into()).or_default().push(name),
                Err(why) => bad.entry(why).or_default().push(name),
            }
        }
        println!("good {good}, kinds {kinds:?}");
        for (why, names) in bad {
            println!("{} {why}: {:?}", names.len(), &names[..names.len().min(5)]);
        }
    }
}
