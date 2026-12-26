//! Which model Lookout thinks with. Finds the local models on this PC (GGUF files) and hosts one
//! itself: a second copy of Lookout runs llama.cpp's engine (its DLLs, no separate server program),
//! so a crash in the engine or the GPU driver never takes the overlay down, and unloading frees
//! every byte. Or it asks Claude or another online API, only after you say yes to that.
//! A server someone else runs is used, never touched.

use crate::config::Config;
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const HOST_FLAG: &str = "--model-host";
const ENGINE: &str = "llama-server-impl.dll";
/// `int llama_server(int argc, char ** argv)`, as the DLL exports it
const ENTRY: &std::ffi::CStr = c"?llama_server@@YAHHPEAPEAD@Z";
const PORT: u16 = 8091;
/// room for 64K of context and the screenshots, on top of the file itself
const ROOM_GB: f32 = 1.5;
/// the same for a model with its own engine, whose context is kept smaller (4 bits)
const ROOM_OWN_GB: f32 = 1.2;
const FAMILIES: [&str; 16] = ["qwen", "gemma", "llama", "mistral", "ministral", "phi", "holo", "fara", "lfm", "sico", "nemotron", "deepseek", "glm", "gpt-oss", "granite", "smol"];

#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    List,
    Which,
    /// by name; the flag is "anyway": load it even if it doesn't fit on the GPU
    Load(String, bool),
    Unload,
    /// an online model: its name, and the "yes" to sending things there
    Online(String, bool),
    /// back to the model on this PC
    Local,
    /// another folder to look for models in
    Folder(String),
}

/// "load the qwen 4b model", "what models do I have", "unload the model". Without the word
/// "model" or a model family's name it's music talk ("load a break").
pub fn words(q: &str) -> Option<Ask> {
    let q = q.trim().trim_end_matches(['.', '!', '?']);
    let l = q.to_lowercase();
    if let Some(r) = l.strip_prefix("/model") {
        return Some(match r.trim() {
            "" => Ask::List,
            "off" | "unload" => Ask::Unload,
            r => load(r),
        });
    }
    if let Some(i) = l.find("models are in ").filter(|i| *i < 12) {
        // same length in lower case for the ASCII before it, so the path keeps its own case
        return q.get(i + 14..).map(|p| Ask::Folder(p.trim().trim_matches('"').to_string()));
    }
    let model = l.split(|c: char| !c.is_alphanumeric()).any(|w| w == "model" || w == "models");
    let w: Vec<&str> = l.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if ["use", "switch", "ask"].contains(&w.first().copied().unwrap_or("")) && (w.contains(&"claude") || w.contains(&"api")) {
        let yes = w.last() == Some(&"yes");
        let name = w.iter().copied().filter(|w| !["use", "switch", "ask", "to", "the", "my", "api", "model", "please", "yes"].contains(w)).collect::<Vec<_>>().join(" ");
        // "ask claude what this chord is" is not a switch
        if w.first() != Some(&"ask") && name.split(' ').count() <= 2 {
            return Some(Ask::Online(name, yes));
        }
    }
    if ["use the local model", "use a local model", "switch to the local model", "go local", "stop using claude"].contains(&l.as_str()) {
        return Some(Ask::Local);
    }
    let family = FAMILIES.iter().any(|f| l.contains(f));
    if model && (l.starts_with("unload") || l.starts_with("eject")) {
        return Some(Ask::Unload);
    }
    if let Some(r) = ["load ", "switch to ", "use "].iter().find_map(|p| l.strip_prefix(p)).filter(|_| model || family) {
        return Some(load(r));
    }
    // or just the name of a model on this PC
    if let Some(Ask::Load(n, any)) = l.strip_prefix("load ").map(load) {
        if n.len() > 3 && !matching(&n, &models()).is_empty() {
            return Some(Ask::Load(n, any));
        }
    }
    if model && ["what models", "which models", "list models", "list my models", "list the models", "show models", "show my models", "find models", "my models"].iter().any(|p| l.starts_with(p)) {
        return Some(Ask::List);
    }
    (model && ["what model", "which model"].iter().any(|p| l.starts_with(p)) && ["you", "using", "loaded", "running", "this"].iter().any(|w| l.contains(w))).then_some(Ask::Which)
}

fn load(r: &str) -> Ask {
    let skip = ["the", "a", "my", "model", "models", "please", "pls", "anyway", "local"];
    let name = r.split_whitespace().filter(|w| !skip.contains(w)).collect::<Vec<_>>().join(" ");
    if name.is_empty() { Ask::List } else { Ask::Load(name, r.contains("anyway")) }
}

/// What is loaded, and where to look: ~/.lookout-studio/models.json. Read for every request, so
/// the overlay and the MCP harness agree on the model.
#[derive(Serialize, Deserialize, Default, Clone)]
struct Saved {
    /// the folder of llama.cpp's DLLs; found by itself next to Lookout or in one of the folders
    #[serde(default)]
    engine: Option<PathBuf>,
    #[serde(default)]
    folders: Vec<PathBuf>,
    #[serde(default)]
    now: Option<Now>,
    /// the online model in use, by name
    #[serde(default)]
    online: Option<String>,
    /// other online APIs that speak the OpenAI chat format
    #[serde(default)]
    apis: Vec<Api>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Api {
    name: String,
    /// the full address, ending in /chat/completions
    endpoint: String,
    model: String,
    /// the NAME of the environment variable that holds the key: the key itself is never in this file
    key_env: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct Now {
    name: String,
    endpoint: String,
    pid: u32,
    /// when that process started: a pid alone can be reused by another program
    born: u64,
    /// the host's own key, so web pages and other programs can't use the model
    key: String,
    #[serde(default)]
    blind: bool,
    #[serde(default)]
    thinks: bool,
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default()
}

fn dir() -> PathBuf {
    if cfg!(test) && std::env::var_os("LOOKOUT_REAL_MODELS").is_none() {
        return std::env::temp_dir().join(format!("lookout-models-{}", std::process::id()));
    }
    home().join(".lookout-studio")
}

fn saved() -> Saved {
    std::fs::read_to_string(dir().join("models.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(s: &Saved) -> Result<()> {
    std::fs::create_dir_all(dir())?;
    let (tmp, to) = (dir().join("models.json.tmp"), dir().join("models.json"));
    std::fs::write(&tmp, serde_json::to_string_pretty(s)?)?;
    Ok(std::fs::rename(tmp, to)?)
}

fn api_of(s: &Saved) -> Option<&Api> {
    s.apis.iter().find(|a| Some(&a.name) == s.online.as_ref())
}

/// Is an online model in use?
pub fn online() -> bool {
    saved().online.is_some()
}

/// A request to the model in `cfg`, with its key.
pub fn post(cfg: &Config, secs: u64) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(secs))).build().into();
    let r = a.post(&cfg.endpoint);
    match &cfg.key {
        Some(k) => r.header("Authorization", format!("Bearer {k}")),
        None => r,
    }
}

/// Point a request at the model in use. An --endpoint given on the command line wins.
pub fn apply(cfg: &mut Config) {
    if cfg.endpoint != Config::default().endpoint {
        return;
    }
    let s = saved();
    if let Some(m) = &s.online {
        // the address also tells the rest of Lookout this isn't on the PC: memories stay out of it
        if let Some(a) = api_of(&s) {
            cfg.endpoint = a.endpoint.clone();
            cfg.model = a.model.clone();
            cfg.key = std::env::var(&a.key_env).ok();
            cfg.think_off = false;
        } else {
            cfg.endpoint = "https://api.anthropic.com".into();
            cfg.claude = Some(m.clone());
        }
    } else if let Some(n) = s.now.filter(|n| process(n, false)) {
        cfg.endpoint = n.endpoint;
        cfg.key = Some(n.key);
        cfg.blind = n.blind;
        cfg.thinks = n.thinks;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub name: String,
    pub file: PathBuf,
    pub gb: f32,
    /// its vision half, when it has one
    pub eyes: Option<PathBuf>,
}

impl Model {
    /// GPU memory it takes, roughly: the files, the context, room to work
    fn need(&self) -> f32 {
        let eyes = self.eyes.as_ref().and_then(|e| std::fs::metadata(e).ok()).map_or(0.0, |m| m.len() as f32 / 1e9);
        if self.engine().is_some() {
            return self.gb + eyes + ROOM_OWN_GB;
        }
        self.gb + eyes + ROOM_GB - self.facts().in_ram
    }

    /// A model that comes with its own engine (a special format): in its folder, or in "bin" beside it.
    fn engine(&self) -> Option<PathBuf> {
        let d = self.file.parent()?;
        [d.to_path_buf(), d.join("bin"), d.parent()?.join("bin")].into_iter().find(|d| d.join(ENGINE).is_file())
    }

    fn facts(&self) -> Facts {
        std::fs::File::open(&self.file).ok().and_then(|f| facts(&mut std::io::BufReader::with_capacity(1 << 20, f))).unwrap_or_default()
    }
}

/// What a model file says about itself.
#[derive(Debug, Default, PartialEq)]
struct Facts {
    /// trained to guess a few words ahead (MTP): the engine can check several at once
    guesses_ahead: bool,
    /// it can think shorter or longer, but not stop thinking
    thinks: bool,
    /// GB of it the engine keeps in ordinary memory: the word table, when the output has its own
    in_ram: f32,
}

/// Reads a GGUF file's settings and its list of tensors, without the tensors.
fn facts<R: std::io::Read + std::io::Seek>(f: &mut std::io::BufReader<R>) -> Option<Facts> {
    use std::io::{BufReader, Read};
    fn n<R: Read>(f: &mut BufReader<R>, bytes: usize) -> Option<u64> {
        let mut b = [0u8; 8];
        f.read_exact(&mut b[..bytes]).ok()?;
        Some(u64::from_le_bytes(b))
    }
    fn text<R: Read>(f: &mut BufReader<R>) -> Option<Vec<u8>> {
        let len = n(f, 8)?;
        let mut b = vec![];
        (len < 16 << 20 && f.take(len).read_to_end(&mut b).ok()? as u64 == len).then_some(b)
    }
    let size = |t: u64| match t {
        0 | 1 | 7 => Some(1),
        2 | 3 => Some(2),
        4..=6 => Some(4),
        10..=12 => Some(8),
        _ => None,
    };
    let mut out = Facts::default();
    if n(f, 4)? != u32::from_le_bytes(*b"GGUF") as u64 {
        return None;
    }
    n(f, 4)?;
    let (tensors, settings) = (n(f, 8)?, n(f, 8)?);
    for _ in 0..settings {
        let key = text(f)?;
        match n(f, 4)? {
            8 => {
                let v = text(f)?;
                let has = |w: &[u8]| v.windows(w.len()).any(|x| x == w);
                if key == b"tokenizer.chat_template" {
                    out.thinks = has(b"reasoning_effort") && !has(b"enable_thinking");
                }
            }
            9 => {
                let (t, len) = (n(f, 4)?, n(f, 8)?);
                match size(t) {
                    Some(s) => f.seek_relative((s as i64).checked_mul(i64::try_from(len).ok()?)?).ok()?,
                    None if t == 8 => {
                        for _ in 0..len {
                            let l = n(f, 8)?;
                            f.seek_relative(i64::try_from(l).ok()?).ok()?;
                        }
                    }
                    None => return None,
                }
            }
            t => {
                let v = n(f, size(t)?)?;
                out.guesses_ahead |= key.ends_with(b".nextn_predict_layers") && v > 0;
            }
        }
    }
    let (mut table, mut own_output, mut starts) = (None, false, vec![]);
    for _ in 0..tensors {
        let name = text(f)?;
        for _ in 0..n(f, 4)? {
            n(f, 8)?;
        }
        n(f, 4)?;
        let at = n(f, 8)?;
        starts.push(at);
        own_output |= name == b"output.weight";
        if name == b"token_embd.weight" {
            table = Some(at);
        }
    }
    if let (Some(at), true) = (table, own_output) {
        let end = starts.into_iter().filter(|s| *s > at).min();
        out.in_ram = end.map_or(0.0, |e| (e - at) as f32 / 1e9);
    }
    Some(out)
}

/// "Qwen3.5-4B-Q4_K_M" and "Qwen3.5-4B-mmproj-F16" are both "qwen354b".
fn core(stem: &str) -> String {
    let mut out = String::new();
    for t in stem.to_lowercase().split(['-', '_', '.', ' ']) {
        let quant = |t: &str| matches!(t, "ud" | "f16" | "bf16" | "f32") || t.trim_start_matches('i').strip_prefix('q').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
        if quant(t) && !out.is_empty() {
            break;
        }
        if t != "mmproj" {
            out.push_str(t);
        }
    }
    out
}

fn walk(d: &Path, depth: usize, out: &mut Vec<(PathBuf, u64)>) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    for e in rd.flatten() {
        let Ok(t) = e.file_type() else { continue };
        let p = e.path();
        let skip = |n: &str| n.starts_with('.') || n == "target" || n == "node_modules";
        if t.is_dir() && depth > 0 && !skip(&e.file_name().to_string_lossy()) {
            walk(&p, depth - 1, out);
        } else if t.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("gguf")) {
            out.push((p, e.metadata().map(|m| m.len()).unwrap_or(0)));
        }
    }
}

fn find_models(folders: &[PathBuf]) -> Vec<Model> {
    let mut files = vec![];
    folders.iter().for_each(|f| walk(f, 5, &mut files));
    files.sort();
    files.dedup();
    let stem = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let is = |p: &Path, w: &[&str]| w.iter().any(|w| stem(p).to_lowercase().contains(w));
    let main = |p: &Path| !is(p, &["mmproj", "dflash", "draft", "embed", "rerank"]);
    let mut out = vec![];
    for (p, size) in files.iter().filter(|(p, _)| main(p)) {
        let mut name = stem(p);
        let mut size = *size;
        // "…-00001-of-00002": one model in parts
        if let Some(i) = name.find("-of-").filter(|i| *i > 6) {
            if !name[..i].ends_with("-00001") {
                continue;
            }
            name.truncate(i - 6);
            size = files.iter().filter(|(q, _)| q.parent() == p.parent() && stem(q).starts_with(&name)).map(|(_, s)| s).sum();
        }
        let near: Vec<&PathBuf> = files.iter().map(|(q, _)| q).filter(|q| q.parent() == p.parent()).collect();
        let eyes: Vec<&PathBuf> = near.iter().copied().filter(|q| is(q, &["mmproj"])).collect();
        let alone = eyes.len() == 1 && near.iter().filter(|q| main(q)).count() == 1;
        let mine = eyes.iter().find(|q| alone || core(&stem(q)) == core(&name)).map(|q| (*q).clone());
        out.push(Model { name, file: p.clone(), gb: size as f32 / 1e9, eyes: mine });
    }
    out
}

fn folders(s: &Saved) -> Vec<PathBuf> {
    let mut f = vec![home().join(".lookout-studio").join("models"), home().join(".lmstudio").join("models")];
    f.extend(s.folders.iter().cloned());
    f
}

pub fn models() -> Vec<Model> {
    find_models(&folders(&saved()))
}

fn flat(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The models a spoken name could mean: every word of it is in the file's name.
fn matching<'a>(said: &str, all: &'a [Model]) -> Vec<&'a Model> {
    if let Some(m) = all.iter().find(|m| flat(&m.name) == flat(said)) {
        return vec![m];
    }
    let w: Vec<String> = said.split_whitespace().map(flat).filter(|w| !w.is_empty()).collect();
    all.iter().filter(|m| !w.is_empty() && w.iter().all(|w| flat(&m.name).contains(w))).collect()
}

/// The folder with the engine's DLLs: the one you set, one shipped with Lookout, or the newest in
/// your folders.
fn find_engine(s: &Saved) -> Option<PathBuf> {
    let has = |d: &PathBuf| d.join(ENGINE).is_file();
    let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("engine")));
    if let Some(d) = s.engine.clone().into_iter().chain(beside).chain([home().join(".lookout-studio").join("engine")]).find(has) {
        return Some(d);
    }
    let subs = |d: &PathBuf| -> Vec<PathBuf> { std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect() };
    let mut all = s.folders.clone();
    let one: Vec<_> = s.folders.iter().flat_map(subs).collect();
    all.extend(one.iter().map(|d| d.join("bin")));
    all.extend(one);
    all.into_iter().filter(has).max_by_key(|d| std::fs::metadata(d.join(ENGINE)).and_then(|m| m.modified()).ok())
}

/// The model host's whole life, in its own process: load the engine and run its server.
pub fn host(args: Vec<String>) -> i32 {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    // argv[0] is the engine's folder, which is also the working folder: the GPU parts load from there
    let Some(dir) = args.first().map(PathBuf::from) else { return 2 };
    let dll: Vec<u16> = dir.join(ENGINE).to_string_lossy().encode_utf16().chain([0]).collect();
    let args: Vec<std::ffi::CString> = args.into_iter().filter_map(|a| std::ffi::CString::new(a).ok()).collect();
    let mut argv: Vec<*mut std::ffi::c_char> = args.iter().map(|a| a.as_ptr().cast_mut()).chain([std::ptr::null_mut()]).collect();
    unsafe {
        let h = LoadLibraryExW(dll.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH);
        if h.is_null() {
            eprintln!("the engine didn't load: {}", std::io::Error::last_os_error());
            return 3;
        }
        let Some(f) = GetProcAddress(h, ENTRY.as_ptr().cast()) else {
            eprintln!("this engine has no llama_server entry: use a newer llama.cpp build");
            return 4;
        };
        let run: extern "C" fn(i32, *mut *mut std::ffi::c_char) -> i32 = std::mem::transmute(f);
        run(args.len() as i32, argv.as_mut_ptr())
    }
}

/// Windows closes the host when this process ends, however it ends.
fn tie_to_us(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::*;
    static JOB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    unsafe {
        let job = *JOB.get_or_init(|| {
            let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut i: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(j, JobObjectExtendedLimitInformation, (&raw const i).cast(), std::mem::size_of_val(&i) as u32);
            j as usize
        });
        AssignProcessToJobObject(job as _, child.as_raw_handle() as _);
    }
}

/// (free, total) GPU memory in GB; None without an NVIDIA card.
fn gpu() -> Option<(f32, f32)> {
    let mut c = std::process::Command::new("nvidia-smi");
    c.args(["--query-gpu=memory.free,memory.total", "--format=csv,noheader,nounits"]);
    let o = String::from_utf8(hidden(&mut c).output().ok()?.stdout).ok()?;
    let mut n = o.lines().next()?.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).map(|mib| mib * 1.048_576 / 1000.0);
    Some((n.next()?, n.next()?))
}

fn hidden(c: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(c, 0x0800_0000);
    c
}

fn get(url: &str, ms: u64) -> Option<Value> {
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_millis(ms))).build().into();
    a.get(url).call().ok()?.body_mut().read_json().ok()
}

/// The name of the model a server on this port has, if one answers.
fn served(port: u16) -> Option<String> {
    let id = get(&format!("http://127.0.0.1:{port}/v1/models"), 1200)?["data"][0]["id"].as_str()?.to_string();
    Some(id.rsplit(['/', '\\']).next().unwrap_or(&id).trim_end_matches(".gguf").to_string())
}

unsafe fn born(h: windows_sys::Win32::Foundation::HANDLE) -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    unsafe {
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let p = t.as_mut_ptr();
        windows_sys::Win32::System::Threading::GetProcessTimes(h, p, p.add(1), p.add(2), p.add(3));
        (t[0].dwHighDateTime as u64) << 32 | t[0].dwLowDateTime as u64
    }
}

/// Is the host we started still running? With `stop`, end it (never another program that got its pid).
fn process(n: &Now, stop: bool) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::*;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | if stop { PROCESS_TERMINATE } else { 0 }, 0, n.pid);
        if h.is_null() {
            return false;
        }
        let ours = born(h) == n.born && WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
        if ours && stop {
            TerminateProcess(h, 0);
            WaitForSingleObject(h, 5000);
        }
        CloseHandle(h);
        ours
    }
}

/// Free the GPU.
pub fn unload() -> Option<String> {
    let mut s = saved();
    let n = s.now.take()?;
    let was = process(&n, true);
    let _ = save(&s);
    was.then_some(n.name)
}

pub fn current() -> Option<String> {
    saved().now.filter(|n| process(n, false)).map(|n| n.name)
}

fn line(m: &Model) -> String {
    format!("{} ({:.1} GB{})", m.name, m.gb, if m.eyes.is_some() { ", sees" } else { "" })
}

pub fn run(a: Ask, say: &dyn Fn(String)) -> Result<String> {
    match a {
        Ask::Which if online() => Ok(format!("I'm using {}, online. \"use the local model\" switches back", saved().online.unwrap_or_default())),
        Ask::Which => Ok(match (current(), served(8080)) {
            (Some(n), _) => format!("I'm using {n}, which I loaded"),
            (None, Some(n)) => format!("I'm using {n}, on the model server already running"),
            _ => "no model is loaded: music requests still work, but I can't chat. Say \"what models do I have\"".into(),
        }),
        Ask::List => {
            let all = models();
            if all.is_empty() {
                bail!("I found no models. Say \"my models are in D:\\models\" with the folder your .gguf files are in");
            }
            let room = gpu().map(|(_, t)| t);
            let (fit, big): (Vec<_>, Vec<_>) = all.iter().partition(|m| room.is_none_or(|t| m.need() <= t || (Model { eyes: None, ..(*m).clone() }).need() <= t));
            let list = |v: &[&Model]| v.iter().map(|m| format!("  {}", line(m))).collect::<Vec<_>>().join("\n");
            let mut out = format!("models on this PC:\n{}", list(&fit));
            if !big.is_empty() {
                out.push_str(&format!("\ntoo big for the GPU, so slow:\n{}", list(&big)));
            }
            out.push_str(&format!("\n{}. Say \"load …\"", current().map(|n| format!("loaded: {n}")).unwrap_or("none loaded by me".into())));
            Ok(out)
        }
        Ask::Local => {
            save(&Saved { online: None, ..saved() })?;
            Ok(match current() {
                Some(n) => format!("back to {n}, on this PC"),
                None => "nothing goes online now. Say \"what models do I have\" to load one".into(),
            })
        }
        Ask::Online(who, yes) => {
            let s = saved();
            let api = s.apis.iter().find(|a| !who.is_empty() && flat(&a.name) == flat(&who));
            let name = match api {
                Some(a) if !a.endpoint.starts_with("https://") => bail!("{}'s address must start with https://, so your key and screen can't be read on the way", a.name),
                Some(a) if std::env::var(&a.key_env).is_err() => bail!("set the environment variable {} to your {} key, then restart Lookout", a.key_env, a.name),
                Some(a) => a.name.clone(),
                None if who.split(' ').next() == Some("claude") => {
                    let which = who.strip_prefix("claude").unwrap_or("").trim();
                    let m = crate::claude::MODELS.iter().find(|(n, _)| *n == if which.is_empty() { "opus" } else { which });
                    m.ok_or_else(|| anyhow!("which Claude: opus, sonnet or haiku?"))?.1.to_string()
                }
                None => bail!("I know Claude (say \"use claude\"){}. Others go in models.json under \"apis\"", s.apis.iter().map(|a| format!(", {}", a.name)).collect::<String>()),
            };
            if !yes {
                return Ok(format!("{name} is online: what you ask, and a picture of your screen, would go to it, and each question costs money on your account there. Your memories stay here. Say \"use {who}, yes\" to switch"));
            }
            save(&Saved { online: Some(name.clone()), ..s })?;
            Ok(format!("using {name} from now on, only when you ask something. \"use the local model\" switches back"))
        }
        Ask::Folder(p) => {
            let p = PathBuf::from(p);
            if !p.is_dir() {
                bail!("there's no folder {}", p.display());
            }
            let mut s = saved();
            if !s.folders.contains(&p) {
                s.folders.push(p.clone());
                save(&s)?;
            }
            Ok(format!("found {} models in there", find_models(&[p]).len()))
        }
        Ask::Unload => Ok(match unload() {
            Some(n) => format!("unloaded {n}"),
            None => "I haven't loaded a model. One running in another program is that program's to unload".into(),
        }),
        Ask::Load(who, anyway) => {
            let s = saved();
            let all = find_models(&folders(&s));
            let hits = matching(&who, &all);
            let mut m = match hits.as_slice() {
                [] => bail!("no model called \"{who}\" on this PC: \"what models do I have\" lists them"),
                [m] => (*m).clone(),
                many => bail!("which one: {}?", many.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ")),
            };
            if let Some(n) = s.now.as_ref().filter(|n| n.name == m.name && process(n, false)) {
                save(&Saved { online: None, ..s.clone() })?;
                return Ok(format!("{} is already loaded", n.name));
            }
            let engine = m.engine().or_else(|| find_engine(&s)).ok_or_else(|| anyhow!("the model engine is missing: unzip a llama.cpp Windows build (github.com/ggml-org/llama.cpp/releases) into {}", home().join(".lookout-studio").join("engine").display()))?;
            if let Some(old) = unload() {
                say(format!("unloaded {old}"));
            }
            if served(PORT).is_some() {
                bail!("something else is using port {PORT}, so I can't start a model there");
            }
            let room = gpu();
            // no room for its vision half? The processor can do the looking, slower; a model with
            // its own engine goes without
            let blind = Model { eyes: None, ..m.clone() };
            let dropped = m.eyes.is_some() && room.is_some_and(|(free, _)| m.need() > free && blind.need() <= free);
            let need = if dropped { blind.need() } else { m.need() };
            let aside = dropped && m.engine().is_none();
            if dropped && !aside {
                m = blind;
            }
            let fits = room.is_none_or(|(free, _)| need <= free);
            if let Some((free, total)) = room.filter(|_| !fits && !anyway) {
                if need <= total {
                    bail!("{} needs about {need:.0} GB on the GPU and {free:.0} GB is free: another program is using it (a model in another app, a game). Close that, or say \"load {who} anyway\"", m.name);
                }
                bail!("{} is too big for this GPU ({:.0} GB of {total:.0}): it would run partly on the processor, slowly. Say \"load {who} anyway\" if you want it", m.name, m.gb);
            }
            say(format!("loading {} (up to a minute or two)…", m.name));
            std::fs::create_dir_all(dir())?;
            let log = dir().join("model.log");
            let key = crate::control::random_token();
            let mut c = std::process::Command::new(std::env::current_exe()?);
            c.arg(HOST_FLAG).arg(&engine).current_dir(&engine).env("LLAMA_API_KEY", &key);
            c.args(["--offline", "--no-webui", "-m"]).arg(&m.file).args(["--host", "127.0.0.1", "--port", &PORT.to_string(), "--alias", &m.name, "-c", "65536", "-fa", "on", "--parallel", "1", "--jinja"]);
            if let Some(e) = &m.eyes {
                c.arg("--mmproj").arg(e);
                if aside {
                    c.args(["--no-mmproj-offload", "--image-max-tokens", "1024"]);
                }
            }
            // special formats don't take the engine's own fitting well (minutes instead of seconds)
            c.args(if m.engine().is_some() { ["-ctk", "q4_0", "-ctv", "q4_0"] } else { ["-ctk", "q8_0", "-ctv", "q8_0"] });
            if fits {
                // the engine's own spare room (1 GB) would push part of a snug model off the GPU
                c.args(if m.engine().is_some() { ["--fit", "off", "-ngl", "99"].as_slice() } else { &["--fit-target", "256"] });
            }
            let facts = m.facts();
            if facts.guesses_ahead {
                c.args(["--spec-type", "draft-mtp"]);
            }
            c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::fs::File::create(&log)?);
            let mut child = hidden(&mut c).spawn().context("couldn't start the model host")?;
            tie_to_us(&child);
            let now = Now { name: m.name.clone(), endpoint: format!("http://127.0.0.1:{PORT}/v1/chat/completions"), pid: child.id(), born: unsafe { born(std::os::windows::io::AsRawHandle::as_raw_handle(&child) as _) }, key, thinks: facts.thinks, blind: m.eyes.is_none() };
            let t = Instant::now();
            loop {
                if get(&format!("http://127.0.0.1:{PORT}/health"), 1000).is_some_and(|v| v["status"] == "ok") {
                    break;
                }
                if let Some(code) = child.try_wait()? {
                    bail!("{} wouldn't load ({code}): {} has the details", m.name, log.display());
                }
                if t.elapsed() > Duration::from_secs(180) {
                    let _ = child.kill();
                    bail!("{} took more than three minutes, so I stopped it", m.name);
                }
                std::thread::sleep(Duration::from_millis(400));
            }
            save(&Saved { now: Some(now), online: None, ..s })?;
            Ok(format!("{} is loaded ({:.0} s){}", m.name, t.elapsed().as_secs_f32(), if aside { " and can see the screen when you ask; looking takes it 20 to 25 seconds, because that part runs on the processor" } else if m.eyes.is_some() { " and can see the screen when you ask" } else if dropped { ": text only, its vision part didn't fit on the GPU beside it" } else { ": text only, it can't see the screen" }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_words_and_music_words() {
        assert_eq!(words("what models do I have?"), Some(Ask::List));
        assert_eq!(words("which model are you using"), Some(Ask::Which));
        assert_eq!(words("load the qwen 4b model"), Some(Ask::Load("qwen 4b".into(), false)));
        assert_eq!(words("load gemma 9b anyway"), Some(Ask::Load("gemma 9b".into(), true)));
        assert_eq!(words("/model holo"), Some(Ask::Load("holo".into(), false)));
        assert_eq!(words("unload the model"), Some(Ask::Unload));
        assert_eq!(words("use claude"), Some(Ask::Online("claude".into(), false)));
        assert_eq!(words("switch to claude haiku, yes"), Some(Ask::Online("claude haiku".into(), true)));
        assert_eq!(words("use the local model"), Some(Ask::Local));
        assert_eq!(words("my models are in D:\\My Models"), Some(Ask::Folder("D:\\My Models".into())));
        for music in ["load a break", "use my samples", "switch to a rhodes", "use ii V I", "make a song about a model", "what is this chord", "load the jungle kit", "ask claude what this chord is"] {
            assert_eq!(words(music), None, "{music}");
        }
    }

    #[test]
    fn finds_models_with_their_eyes_and_parts() {
        let d = std::env::temp_dir().join(format!("lookout-gguf-{}", std::process::id()));
        std::fs::create_dir_all(d.join("big")).unwrap();
        for f in ["Tiny3.5-4B-Q4_K_M.gguf", "Tiny3.5-4B-mmproj-F16.gguf", "Other-2B.Q8_0.gguf", "draft-Tiny.gguf", "big/Huge-35B-UD-Q2_K-00001-of-00002.gguf", "big/Huge-35B-UD-Q2_K-00002-of-00002.gguf", "big/mmproj-Else-F16.gguf"] {
            std::fs::write(d.join(f), [0u8; 1000]).unwrap();
        }
        let m = find_models(&[d.clone(), d.clone()]);
        let name = |n: &str| m.iter().find(|m| m.name == n).unwrap_or_else(|| panic!("{n} in {m:?}"));
        assert_eq!(m.len(), 3, "{m:?}");
        assert!(name("Tiny3.5-4B-Q4_K_M").eyes.is_some());
        assert!(name("Other-2B.Q8_0").eyes.is_none());
        assert!((name("Huge-35B-UD-Q2_K").gb - 2e-6).abs() < 1e-9);
        assert_eq!(name("Other-2B.Q8_0").facts(), Facts::default(), "not a real model file");
        assert_eq!(matching("tiny 4b", &m).len(), 1);
        assert_eq!(matching("b", &m).len(), 3);
        assert!(matching("nothing", &m).is_empty());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn reads_what_a_model_file_says() {
        let s = |t: &str| [&(t.len() as u64).to_le_bytes()[..], t.as_bytes()].concat();
        let file = |template: &str, output: &str| {
            let mut b = [&b"GGUF"[..], &3u32.to_le_bytes(), &3u64.to_le_bytes(), &3u64.to_le_bytes()].concat();
            b.extend([s("x.nextn_predict_layers"), 4u32.to_le_bytes().to_vec(), 1u32.to_le_bytes().to_vec()].concat());
            b.extend([s("tokenizer.tokens"), 9u32.to_le_bytes().to_vec(), 8u32.to_le_bytes().to_vec(), 2u64.to_le_bytes().to_vec(), s("a"), s("bc")].concat());
            b.extend([s("tokenizer.chat_template"), 8u32.to_le_bytes().to_vec(), s(template)].concat());
            for (name, at) in [("token_embd.weight", 0u64), ("blk.0.weight", 2_000_000_000), (output, 3_000_000_000)] {
                b.extend([s(name), 1u32.to_le_bytes().to_vec(), 5u64.to_le_bytes().to_vec(), 0u32.to_le_bytes().to_vec(), at.to_le_bytes().to_vec()].concat());
            }
            facts(&mut std::io::BufReader::new(std::io::Cursor::new(b)))
        };
        assert_eq!(file("{{ reasoning_effort }}", "output.weight"), Some(Facts { guesses_ahead: true, thinks: true, in_ram: 2.0 }));
        assert_eq!(file("reasoning_effort, enable_thinking", "blk.1.weight"), Some(Facts { guesses_ahead: true, thinks: false, in_ram: 0.0 }));
    }

    #[test]
    fn a_model_that_always_thinks_gets_room_for_it() {
        let ask = |thinks, quick| {
            let mut b = serde_json::json!({"max_tokens": 700});
            Config { thinks, ..Default::default() }.thinking(&mut b, quick);
            (b["max_tokens"].as_u64().unwrap(), b["chat_template_kwargs"].clone())
        };
        assert_eq!(ask(true, true), (2700, serde_json::json!({"reasoning_effort": "low"})));
        assert_eq!(ask(true, false), (2700, serde_json::json!({"reasoning_effort": "medium"})));
        assert_eq!(ask(false, false), (700, serde_json::json!({"enable_thinking": false})));
    }

    #[test]
    fn online_needs_a_yes_and_never_counts_as_this_pc() {
        let say = |_: String| {};
        assert!(run(Ask::Online("claude".into(), false), &say).unwrap().contains("costs money"));
        assert!(!online(), "asking first changes nothing");
        run(Ask::Online("claude".into(), true), &say).unwrap();
        let mut c = Config::default();
        apply(&mut c);
        assert_eq!(c.claude.as_deref(), Some("claude-opus-5-6"));
        assert!(!crate::act::is_local(&c.endpoint), "memories stay out");
        run(Ask::Local, &say).unwrap();
        let mut c = Config::default();
        apply(&mut c);
        assert!(c.claude.is_none() && crate::act::is_local(&c.endpoint));
    }

    /// Asks the model that is loaded right now to look at a picture:
    /// LOOKOUT_REAL_MODELS=1 cargo test --release real_ask -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_ask() {
        let mut c = Config { voice: crate::config::Voice::Plain, frames: 1, ..Default::default() };
        apply(&mut c);
        assert!(crate::act::is_local(&c.endpoint), "never a paid model in a test");
        let mut img = image::RgbaImage::from_pixel(1024, 576, image::Rgba([240, 240, 240, 255]));
        for (x, y) in (600..800).flat_map(|x| (200..400).map(move |y| (x, y))) {
            img.put_pixel(x, y, image::Rgba([220, 20, 20, 255]));
        }
        let (r, ms) = crate::model::ask(&c, &[img], Some("what colour is the square?")).unwrap();
        println!("{ms} ms: {} {:?}", r.summary, r.detections);
        if c.blind {
            assert!(!r.summary.is_empty() && r.detections.is_empty());
            return;
        }
        assert!(r.summary.to_lowercase().contains("red"), "{}", r.summary);
        let d = &r.detections[0];
        assert!((d.x0 - 0.586).abs() < 0.05 && (d.y1 - 0.694).abs() < 0.05, "{d:?}");
    }

    #[test]
    fn an_endpoint_on_the_command_line_wins() {
        let mut c = Config { endpoint: "http://127.0.0.1:9999/v1/chat/completions".into(), ..Default::default() };
        apply(&mut c);
        assert!(c.endpoint.contains("9999"));
    }
}
